#[path = "../src/protocol_session_ledger_v1.rs"]
mod protocol_session_ledger_v1;
use protocol_session_ledger_v1::{Cancellation, Handle, Ledger, Pending, Rule};
use std::collections::BTreeSet;
use std::sync::{Arc, Barrier};

fn ledger(limit: u64) -> Ledger {
    Ledger::new("Unopened", "Closed", 2, limit, vec![
        Rule {from:"Unopened".into(), request:"Open".into(), to:"Opened".into(), reply:"Opened".into()},
        Rule {from:"Opened".into(), request:"Close".into(), to:"Closed".into(), reply:"Closed".into()},
    ]).unwrap()
}
#[derive(Clone, Copy, Debug)]
enum Op { Open, Close, Admit, Commit, Reply, Wrong, Cancel, Complete, Abort, Restart }
type Event = (usize, Op);
type State = [u8; 3];
fn oracle(mut s: State, (i, op): Event) -> (State, bool) {
    if matches!(op, Op::Restart) {
        let ok = s[2] == 0;
        return ([9, 9, (s[2]+1).min(2)], ok);
    }
    let old = s[i];
    s[i] = match op {
        Op::Open if old == 0 => 1,
        Op::Close if old == 4 => 5,
        Op::Admit if old == 1 || old == 5 => old+1,
        Op::Commit if old == 2 || old == 6 => old+1,
        Op::Reply if old == 3 || old == 7 => old+1,
        Op::Cancel if (1..=3).contains(&old) || (5..=7).contains(&old) => 9,
        Op::Complete if old == 8 => 9,
        Op::Abort if old == 0 || old == 4 || old == 8 => 9,
        _ => old,
    };
    (s, s[i] != old)
}
struct Replay {
    ledger: Ledger,
    handles: [Arc<Handle>; 2],
    pending: [Option<Arc<Pending>>; 2],
    closing: [bool; 2],
}
impl Replay {
    fn new() -> Self {
        let ledger = ledger(2);
        let handles = [ledger.open().unwrap(), ledger.open().unwrap()];
        Self {ledger, handles, pending:[None,None], closing:[false,false]}
    }
    fn apply(&mut self, (i, op): Event, before: State) -> bool {
        match op {
            Op::Open | Op::Close => {
                let closing = matches!(op, Op::Close);
                let Some(p) = self.ledger.prepare(&self.handles[i], if closing {"Close"} else {"Open"}) else {return false;};
                self.pending[i] = Some(p); self.closing[i] = closing; true
            }
            Op::Complete => self.ledger.complete(&self.handles[i]),
            Op::Abort => self.ledger.abort(&self.handles[i]),
            Op::Restart => self.ledger.restart(),
            _ => {
                let Some(p) = self.pending[i].as_ref() else {return false;};
                let expected = if self.closing[i] {"Closed"} else {"Opened"};
                match op {
                    Op::Admit => self.ledger.admit(p),
                    Op::Commit => self.ledger.commit(p),
                    Op::Cancel => {
                        let expected = match before[i] {
                            1 | 5 => Cancellation::NotAdmitted,
                            2 | 6 => Cancellation::OutcomeUnknown,
                            3 | 7 => Cancellation::Committed,
                            _ => Cancellation::Rejected,
                        };
                        let actual = self.ledger.cancel_outcome(p);
                        assert_eq!(actual, expected);
                        actual != Cancellation::Rejected
                    },
                    Op::Wrong => self.ledger.reply(p, if self.closing[i] {"Opened"} else {"Closed"}).is_some(),
                    Op::Reply => {
                        let Some(h) = self.ledger.reply(p, expected) else {return false;};
                        assert_eq!(h.state(), expected); self.handles[i] = h; true
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
}
#[test]
fn bounded_replay_matches_independent_oracle() {
    let mut events = Vec::new();
    for i in 0..2 {
        for op in [Op::Open,Op::Close,Op::Admit,Op::Commit,Op::Reply,Op::Wrong,Op::Cancel,Op::Complete,Op::Abort] {
            events.push((i,op));
        }
    }
    events.push((0,Op::Restart));
    let initial = [0,0,0];
    let mut seen = BTreeSet::from([initial]);
    let mut queue: Vec<(State,Vec<Event>)> = vec![(initial,vec![])];
    let (mut attempts, mut accepted) = (0,0);
    let mut cursor = 0;
    while cursor < queue.len() {
        let (state, trace) = queue[cursor].clone(); cursor += 1;
        for &event in &events {
            let mut r = Replay::new(); let mut s = initial;
            for &prev in &trace {
                let (next, ok) = oracle(s,prev); assert_eq!(r.apply(prev,s),ok); s=next;
            }
            assert_eq!(state,s);
            let (next, ok)=oracle(s,event);
            assert_eq!(r.apply(event,s),ok,"trace {trace:?}, event {event:?}");
            attempts+=1; if ok {accepted+=1;}
            if seen.insert(next) {let mut t=trace.clone(); t.push(event); queue.push((next,t));}
        }
    }
    assert_eq!((seen.len(),attempts,accepted),(102,1938,460));
}
#[test]
fn cancellation_exhaustion_and_foreign_authority() {
    let l=ledger(4); let other=ledger(4);
    let h=l.open().unwrap(); let foreign=other.open().unwrap();
    assert!(l.prepare(&foreign,"Open").is_none());
    let p=l.prepare(&h,"Open").unwrap();
    assert!(!other.admit(&p));
    assert_eq!(l.cancel_outcome(&p),Cancellation::NotAdmitted);
    assert_eq!(l.cancel_outcome(&p),Cancellation::Rejected);
    let p=l.prepare(&l.open().unwrap(),"Open").unwrap();
    assert!(l.admit(&p));
    assert_eq!(l.cancel_outcome(&p),Cancellation::OutcomeUnknown);
    let p=l.prepare(&l.open().unwrap(),"Open").unwrap();
    assert!(l.admit(&p)&&l.commit(&p));
    assert_eq!(l.cancel_outcome(&p),Cancellation::Committed);
    assert!(l.reply(&p,"Opened").is_none());
    let h=l.open().unwrap(); assert!(l.abort(&h)&&!l.abort(&h)); assert!(l.open().is_none());
    assert!(l.restart()); assert!(l.prepare(&h,"Open").is_none());
    let tiny=ledger(1); let h=tiny.open().unwrap(); let p=tiny.prepare(&h,"Open").unwrap();
    assert!(tiny.admit(&p)&&tiny.commit(&p));
    let h=tiny.reply(&p,"Opened").unwrap(); assert!(tiny.prepare(&h,"Close").is_none());
    assert!(!tiny.restart()); assert!(tiny.open().is_none());
}
#[test]
fn concurrent_settlement_commit_and_restart() {
    for _ in 0..200 {
        let l=ledger(2); let p=l.prepare(&l.open().unwrap(),"Open").unwrap();
        assert!(l.admit(&p)&&l.commit(&p));
        let gate=Barrier::new(2);
        let (reply,cancel)=std::thread::scope(|s| {
            let a=s.spawn(|| {gate.wait();l.reply(&p,"Opened").is_some()});
            let b=s.spawn(|| {gate.wait();l.cancel(&p)});
            (a.join().unwrap(),b.join().unwrap())
        });
        assert_ne!(reply,cancel); assert!(l.reply(&p,"Opened").is_none());
        let l=ledger(2); let p=l.prepare(&l.open().unwrap(),"Open").unwrap(); assert!(l.admit(&p));
        let gate=Barrier::new(2);
        let (commit,outcome)=std::thread::scope(|s| {
            let a=s.spawn(|| {gate.wait();l.commit(&p)});
            let b=s.spawn(|| {gate.wait();l.cancel_outcome(&p)});
            (a.join().unwrap(),b.join().unwrap())
        });
        assert_eq!(outcome,if commit {Cancellation::Committed} else {Cancellation::OutcomeUnknown});
        assert!(l.reply(&p,"Opened").is_none());
        let l=ledger(2); let p=l.prepare(&l.open().unwrap(),"Open").unwrap(); assert!(l.admit(&p)&&l.commit(&p));
        let gate=Barrier::new(2);
        let (reply,restart)=std::thread::scope(|s| {
            let a=s.spawn(|| {gate.wait();l.reply(&p,"Opened")});
            let b=s.spawn(|| {gate.wait();l.restart()});
            (a.join().unwrap(),b.join().unwrap())
        });
        assert!(restart); if let Some(h)=reply {assert!(l.prepare(&h,"Close").is_none());}
        let fresh=l.open().unwrap(); assert!(l.prepare(&fresh,"Open").is_some());
        assert!(l.reply(&p,"Opened").is_none());
    }
}

fn looping_ledger(limit: u64, capacity: usize) -> Ledger {
    Ledger::new("Start", "End", capacity, limit, vec![
        Rule { from:"Start".into(), request:"Read".into(), to:"Start".into(), reply:"Ack".into() },
        Rule { from:"Start".into(), request:"Close".into(), to:"End".into(), reply:"Ack".into() },
    ]).unwrap()
}

#[test]
fn restart_matrix_matches_native_and_java() {
    let mut cases = 0;
    for limit in 1..=4 {
        for generation in 1..=limit {
            for phase in 0..4 {
                let l = looping_ledger(limit, 1);
                for _ in 1..generation { assert!(l.restart()); }
                for _ in 1..limit { assert!(l.abort(&l.open().unwrap())); }
                let old = l.open().unwrap();
                let pending = if phase == 0 { None } else { Some(l.prepare(&old, "Close").unwrap()) };
                if let Some(p) = &pending {
                    if phase >= 2 { assert!(l.admit(p)); }
                    if phase >= 3 { assert!(l.commit(p)); }
                }
                assert_eq!(l.restart(), generation < limit);
                let fresh = l.open();
                assert_eq!(fresh.is_some(), generation < limit);
                let next = fresh.map(|h| {
                    let p = l.prepare(&h, "Close").unwrap();
                    assert!(l.admit(&p) && l.commit(&p)); p
                });
                assert!(l.prepare(&old, "Close").is_none() && !l.abort(&old) && !l.complete(&old));
                if let Some(p) = pending {
                    assert!(!l.admit(&p) && !l.commit(&p) && !l.cancel(&p) && l.reply(&p,"Ack").is_none());
                }
                if let Some(p) = next {
                    let h = l.reply(&p,"Ack").unwrap();
                    assert!(l.complete(&h) && !l.complete(&h));
                }
                if generation == limit { assert!(!l.restart() && l.open().is_none()); }
                cases += 1;
            }
        }
    }
    for limit in 2..=4 {
        let l = looping_ledger(limit, 1);
        for _ in 1..limit { assert!(l.restart()); }
        assert!(!l.restart() && l.open().is_none() && !l.restart());
        cases += 1;
    }
    assert_eq!(cases, 43);
}

#[test]
fn ordinal_matrix_matches_native_and_java() {
    let mut cases = 0;
    for limit in 1..=4 {
        for terminal in [false,true] {
            let l = looping_ledger(limit, 2);
            let mut h = l.open().unwrap();
            let mut previous: Option<Arc<Pending>> = None;
            for i in 1..=limit {
                let p = l.prepare(&h, if terminal && i == limit {"Close"} else {"Read"}).unwrap();
                assert!(!l.abort(&h) && l.admit(&p) && l.commit(&p));
                if let Some(old) = previous {
                    assert!(l.reply(&old,"Ack").is_none() && !l.cancel(&old));
                }
                h = l.reply(&p,"Ack").unwrap();
                previous = Some(p);
            }
            let old = previous.unwrap();
            assert!(l.reply(&old,"Ack").is_none() && !l.cancel(&old));
            if terminal { assert!(l.complete(&h) && !l.complete(&h)); }
            else {
                assert!(l.prepare(&h,"Unknown").is_none());
                assert!(l.prepare(&h,"Read").is_none() && !l.abort(&h) && !l.complete(&h));
            }
            let fresh = l.open();
            assert_eq!(fresh.is_some(), limit > 1);
            if let Some(h) = fresh {
                let p = l.prepare(&h,"Close").unwrap();
                assert!(l.admit(&p) && l.commit(&p));
                assert!(l.complete(&l.reply(&p,"Ack").unwrap()));
            }
            cases += 1;
        }
        let l = looping_ledger(limit, 1);
        let mut h = l.open().unwrap();
        for _ in 0..limit {
            let p = l.prepare(&h,"Read").unwrap();
            assert!(l.admit(&p) && l.commit(&p));
            h = l.reply(&p,"Ack").unwrap();
        }
        assert!(l.prepare(&h,"Unknown").is_none() && l.abort(&h) && !l.abort(&h));
        cases += 1;
    }
    assert_eq!(cases, 12);
}

#[test]
fn independent_ledgers_reject_colliding_authorities() {
    let mut cases = 0;
    for limit in 1..=4 {
        for generation in 1..=limit {
            let l = looping_ledger(limit, 1);
            let m = looping_ledger(limit, 1);
            for _ in 1..generation { assert!(l.restart() && m.restart()); }
            let mut h = l.open().unwrap();
            let mut foreign = m.open().unwrap();
            assert!(l.prepare(&foreign,"Read").is_none() && m.prepare(&h,"Read").is_none());
            for _ in 1..=limit {
                let p = l.prepare(&h,"Read").unwrap();
                let q = m.prepare(&foreign,"Read").unwrap();
                assert!(!l.admit(&q) && !m.admit(&p));
                assert!(l.admit(&p) && m.admit(&q));
                assert!(!l.commit(&q) && !m.commit(&p));
                assert!(l.commit(&p) && m.commit(&q));
                assert!(l.reply(&q,"Ack").is_none() && m.reply(&p,"Ack").is_none());
                assert_eq!(l.cancel_outcome(&q),Cancellation::Rejected);
                assert_eq!(m.cancel_outcome(&p),Cancellation::Rejected);
                assert!(l.reply(&p,"Wrong").is_none() && m.reply(&q,"Wrong").is_none());
                h = l.reply(&p,"Ack").unwrap();
                foreign = m.reply(&q,"Ack").unwrap();
                assert!(!l.abort(&foreign) && !m.abort(&h));
                cases += 1;
            }
            assert!(l.abort(&h) && m.abort(&foreign));
        }
    }
    assert_eq!(cases, 30);
}

#[test]
fn capacity_settlement_preserves_issuance_and_other_slots() {
    let mut cases = 0;
    for capacity in 1usize..=4 {
        for extra in 1u64..=4 {
            for settlement in 0..5 {
                let l = looping_ledger(capacity as u64 + extra, capacity);
                let mut handles = Vec::new();
                for _ in 0..capacity { handles.push(l.open().unwrap()); }
                for _ in 0..3 { assert!(l.open().is_none()); }
                let victim = handles.pop().unwrap();
                if settlement == 0 { assert!(l.abort(&victim)); }
                else {
                    let p = l.prepare(&victim,"Close").unwrap();
                    assert!(l.open().is_none());
                    if settlement >= 2 { assert!(l.admit(&p) && l.open().is_none()); }
                    if settlement >= 3 { assert!(l.commit(&p) && l.open().is_none()); }
                    if settlement == 4 {
                        let h = l.reply(&p,"Ack").unwrap();
                        assert!(l.open().is_none() && l.complete(&h));
                    } else {
                        let expected = match settlement {
                            1 => Cancellation::NotAdmitted,
                            2 => Cancellation::OutcomeUnknown,
                            _ => Cancellation::Committed,
                        };
                        assert_eq!(l.cancel_outcome(&p),expected);
                    }
                    assert!(!l.cancel(&p) && l.reply(&p,"Ack").is_none());
                }
                assert!(!l.abort(&victim));
                for _ in 0..extra {
                    let h = l.open().unwrap();
                    assert!(l.open().is_none() && l.abort(&h));
                }
                assert!(l.open().is_none());
                for h in handles {
                    let p = l.prepare(&h,"Close").unwrap();
                    assert!(l.admit(&p) && l.commit(&p));
                    assert!(l.complete(&l.reply(&p,"Ack").unwrap()));
                }
                assert!(l.open().is_none());
                cases += 1;
            }
        }
    }
    assert_eq!(cases,80);
}

#[test]
fn concurrent_capacity_and_issuance_admission() {
    for _ in 0..100 {
        for last_id in [false, true] {
            let l = looping_ledger(if last_id {1} else {3}, if last_id {2} else {1});
            let gate = Barrier::new(2);
            let (a,b) = std::thread::scope(|scope| {
                let a = scope.spawn(|| { gate.wait(); l.open() });
                let b = scope.spawn(|| { gate.wait(); l.open() });
                (a.join().unwrap(), b.join().unwrap())
            });
            assert_ne!(a.is_some(),b.is_some());
            assert!(l.open().is_none());
            assert!(l.abort(&a.or(b).unwrap()));
            for _ in 0..(if last_id {0} else {2}) {
                assert!(l.abort(&l.open().unwrap()));
            }
            assert!(l.open().is_none());
        }
        for full in [false,true] {
            let l = looping_ledger(3, if full {1} else {2});
            let old = l.open().unwrap();
            let gate = Barrier::new(2);
            let (fresh,settled) = std::thread::scope(|scope| {
                let a = scope.spawn(|| { gate.wait(); l.open() });
                let b = scope.spawn(|| { gate.wait(); l.abort(&old) });
                (a.join().unwrap(), b.join().unwrap())
            });
            assert!(settled && !l.abort(&old));
            if !full { assert!(fresh.is_some()); }
            let remaining = if let Some(h) = fresh { assert!(l.abort(&h)); 1 } else { 2 };
            for _ in 0..remaining { assert!(l.abort(&l.open().unwrap())); }
            assert!(l.open().is_none());
        }
    }
}

#[test]
fn concurrent_prepare_abort_admit_and_final_restart() {
    for _ in 0..100 {
        let l = looping_ledger(3, 1);
        let h = l.open().unwrap();
        let gate = Barrier::new(2);
        let (a,b) = std::thread::scope(|scope| {
            let a = scope.spawn(|| { gate.wait(); l.prepare(&h,"Read") });
            let b = scope.spawn(|| { gate.wait(); l.prepare(&h,"Read") });
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_ne!(a.is_some(),b.is_some());
        let p = a.or(b).unwrap();
        assert!(!l.abort(&h) && l.open().is_none());
        let gate = Barrier::new(2);
        let (admitted,outcome) = std::thread::scope(|scope| {
            let a = scope.spawn(|| { gate.wait(); l.admit(&p) });
            let b = scope.spawn(|| { gate.wait(); l.cancel_outcome(&p) });
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_eq!(outcome, if admitted { Cancellation::OutcomeUnknown } else { Cancellation::NotAdmitted });
        assert!(!l.admit(&p) && !l.commit(&p) && !l.cancel(&p));
        let h = l.open().unwrap();
        let gate = Barrier::new(2);
        let (p,aborted) = std::thread::scope(|scope| {
            let a = scope.spawn(|| { gate.wait(); l.prepare(&h,"Read") });
            let b = scope.spawn(|| { gate.wait(); l.abort(&h) });
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_ne!(p.is_some(),aborted);
        if let Some(p) = p { assert!(l.cancel(&p)); }
        assert!(l.abort(&l.open().unwrap()) && l.open().is_none());
        let m = looping_ledger(2, 1);
        let h = m.open().unwrap();
        let p = m.prepare(&h,"Read").unwrap();
        let gate = Barrier::new(2);
        let (a,b) = std::thread::scope(|scope| {
            let a = scope.spawn(|| { gate.wait(); m.restart() });
            let b = scope.spawn(|| { gate.wait(); m.restart() });
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_ne!(a,b);
        assert!(m.open().is_none() && !m.restart() && !m.admit(&p) && !m.cancel(&p));
    }
    println!("PASS authority races=400 HOST_ONLY");
}

mod lifecycle_history {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Copy, Debug)]
    enum LifeOp { Admit, Commit, Reply, Wrong, Cancel, Complete, Restart }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Outcome { No, Yes, End, InvalidReply, NotAdmitted, Unknown, Committed, Rejected }
    #[derive(Clone, Copy, Debug)]
    struct Observed { op: LifeOp, site: usize, start: usize, finish: usize, out: Outcome }
    type Phases = [u8; 2];

    // One terminal edge per session; restart budget exceeds the three racing calls.
    // Independent oracle, not an implementation or a weak-memory proof.
    fn step(mut state: Phases, event: Observed) -> (Phases, Outcome) {
        use LifeOp::*;
        use Outcome::*;
        if matches!(event.op, Restart) { return ([5, 5], Yes); }
        let p = &mut state[event.site];
        let out = match event.op {
            Admit if *p == 1 => { *p = 2; Yes }
            Commit if *p == 2 => { *p = 3; Yes }
            Reply if *p == 3 => { *p = 4; End }
            Cancel => {
                let result = match *p { 1 => NotAdmitted, 2 => Unknown, 3 => Committed, _ => Rejected };
                if result != Rejected { *p = 5; }
                result
            }
            Complete if *p == 4 => { *p = 5; Yes }
            _ => No,
        };
        (state, out)
    }
    fn accepts(history: &[Observed], state: Phases) -> bool {
        assert!(history.len() <= 20);
        fn search(h: &[Observed], state: Phases, used: u32) -> bool {
            if used == (1u32 << h.len()) - 1 { return true; }
            for (i, e) in h.iter().enumerate() {
                let bit = 1u32 << i;
                if used & bit != 0 { continue; }
                if h.iter().enumerate().any(|(j, other)| used & (1u32 << j) == 0 && other.finish < e.start) { continue; }
                let (next, expected) = step(state, *e);
                if expected == e.out && search(h, next, used | bit) { return true; }
            }
            false
        }
        search(history, state, 0)
    }
    fn controls() {
        use LifeOp::*;
        use Outcome::*;
        let e = |op, site, start, finish, out| Observed { op, site, start, finish, out };
        assert!(!accepts(&[e(Commit,0,0,1,Yes)], [1,1]));
        assert!(!accepts(&[e(Reply,0,0,1,End),e(Reply,0,2,3,End)], [3,3]));
        assert!(!accepts(&[e(Cancel,0,0,1,NotAdmitted)], [3,3]));
        assert!(!accepts(&[e(Wrong,0,0,1,End)], [3,3]));
        assert!(!accepts(&[e(Cancel,0,0,1,Committed),e(Commit,1,2,3,No)], [3,2]));
        assert!(!accepts(&[e(Restart,0,0,1,Yes),e(Reply,1,2,3,End)], [3,3]));
        assert!(accepts(&[e(Commit,0,0,3,Yes),e(Cancel,0,1,2,Committed)], [2,1]));
        assert!(accepts(&[e(Commit,0,0,3,No),e(Cancel,0,1,2,Unknown)], [2,1]));
    }
    fn sample(initial: Phases, choices: [usize; 3]) {
        use LifeOp::*;
        use Outcome::*;
        let l = Ledger::new("Start", "End", 2, 8, vec![
            Rule {from:"Start".into(),request:"go".into(),to:"End".into(),reply:"End".into()},
        ]).unwrap();
        let pending: [Arc<Pending>;2] = std::array::from_fn(|i| {
            let p = l.prepare(&l.open().unwrap(), "go").unwrap();
            if initial[i] >= 2 { assert!(l.admit(&p)); }
            if initial[i] >= 3 { assert!(l.commit(&p)); }
            p
        });
        let clock = AtomicUsize::new(0);
        let gate = Barrier::new(3);
        // No mutable authority is published during the race: each worker receives only fixed pending tickets.
        let call = |op: LifeOp, site: usize, terminal: Option<&Arc<Handle>>| {
            let start = clock.fetch_add(1, Ordering::SeqCst);
            let mut returned = None;
            let p = &pending[site];
            let yes = |b| if b { Yes } else { No };
            let out = match op {
                Admit => yes(l.admit(p)),
                Commit => yes(l.commit(p)),
                Reply | Wrong => {
                    returned = l.reply(p, if matches!(op, Reply) {"End"} else {"Wrong"});
                    match returned.as_ref() {
                        None => No,
                        Some(h) if h.state() == "End" => End,
                        Some(_) => InvalidReply,
                    }
                }
                Cancel => match l.cancel_outcome(p) {
                    Cancellation::Rejected => Rejected,
                    Cancellation::NotAdmitted => NotAdmitted,
                    Cancellation::OutcomeUnknown => Unknown,
                    Cancellation::Committed => Committed,
                },
                Complete => yes(terminal.is_some_and(|h| l.complete(h))),
                Restart => yes(l.restart()),
            };
            (Observed {op,site,start,finish:clock.fetch_add(1,Ordering::SeqCst),out}, returned)
        };
        let run = |choice| {
            gate.wait();
            let ops = [Admit,Commit,Reply,Wrong,Cancel];
            if choice == 10 { call(Restart,0,None) }
            else { call(ops[choice % 5],choice / 5,None) }
        };
        let observed = std::thread::scope(|scope| {
            let a = scope.spawn(|| run(choices[0]));
            let b = scope.spawn(|| run(choices[1]));
            let c = scope.spawn(|| run(choices[2]));
            [a.join().unwrap(),b.join().unwrap(),c.join().unwrap()]
        });
        let mut history = Vec::new();
        let mut terminal: [Option<Arc<Handle>>;2] = [None,None];
        for (event, returned) in observed {
            if returned.is_some() {
                assert!(terminal[event.site].is_none());
                terminal[event.site] = returned;
            }
            history.push(event);
        }
        // Ordered residual probes check actual returned terminal authority and all stale pending operations.
        for i in 0..2 {
            for op in [Admit,Commit,Wrong,Reply,Cancel,Complete,Complete] {
                let (event, returned) = call(op,i,terminal[i].as_ref());
                if returned.is_some() {
                    assert!(terminal[i].is_none());
                    terminal[i] = returned;
                }
                history.push(event);
            }
        }
        assert!(accepts(&history,initial), "no legal lifecycle serialization: {history:?}");
        let a = l.open().unwrap();
        let b = l.open().unwrap();
        assert!(l.open().is_none() && l.abort(&a) && l.abort(&b));
    }
    #[test]
    fn two_session_concurrent_lifecycle_histories() {
        controls();
        let mut cases = 0;
        for a in 1..=3 { for b in 1..=3 {
            for x in 0..11 { for y in 0..11 { for z in 0..11 {
                sample([a,b],[x,y,z]); cases += 1;
            }}}
        }}
        assert_eq!(cases,11979);
        println!("PASS two-session histories=11979 negative=6 positive=2 HOST_ONLY");
    }
}
