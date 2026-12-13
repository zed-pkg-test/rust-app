//! Finite retry/cancellation oracle, not production worker implementation.
use std::collections::{HashSet, VecDeque};

const N: usize = 3;
const CAP: usize = 2;
const MAX: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Phase {
    Waiting,
    Running,
    Draining,
    Verified,
    Failed,
    Cancelled,
    Blocked,
}
use Phase::*;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Job {
    phase: Phase,
    attempt: u8,
    after_drain: Option<Phase>,
}

impl Job {
    fn new(phase: Phase, attempt: u8) -> Self {
        Self { phase, attempt, after_drain: None }
    }
    fn draining(attempt: u8, after: Phase) -> Self {
        Self { phase: Draining, attempt, after_drain: Some(after) }
    }
}

type State = [Job; N];
type Deps = [Vec<usize>; N];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mutation {
    None,
    EarlyRelease,
    SkipDrain,
    Stale,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    Start,
    Result(u8),
    Failure,
    Cancel,
    Fault,
    Retire,
}

#[derive(Debug, Default, Eq, PartialEq)]
struct Counts {
    states: usize,
    transitions: usize,
    terminal: usize,
}

fn graph(mask: usize) -> Deps {
    let mut deps: Deps = std::array::from_fn(|_| Vec::new());
    let mut bit = 0;
    for (i, parents) in deps.iter_mut().enumerate() {
        for j in 0..i {
            if mask & (1 << bit) != 0 {
                parents.push(j);
            }
            bit += 1;
        }
    }
    deps
}

fn normalize(s: &mut State, deps: &Deps) {
    for i in 0..N {
        if s[i].phase == Waiting
            && deps[i].iter().any(|&p| matches!(s[p].phase, Failed | Cancelled | Blocked))
        {
            s[i].phase = Blocked;
        }
    }
}

fn physical(s: &State) -> usize {
    s.iter().filter(|j| matches!(j.phase, Running | Draining)).count()
}

fn successors(s: State, deps: &Deps, mutation: Mutation) -> Vec<(usize, Job, Event)> {
    let occupied = if mutation == Mutation::EarlyRelease {
        s.iter().filter(|j| j.phase == Running).count()
    } else {
        physical(&s)
    };
    let mut next = Vec::new();
    for (i, j) in s.iter().copied().enumerate() {
        let a = j.attempt;
        match j.phase {
            Waiting => {
                if a < MAX && occupied < CAP && deps[i].iter().all(|&p| s[p].phase == Verified) {
                    next.push((i, Job::new(Running, a + 1), Event::Start));
                }
                next.push((i, Job::new(Cancelled, a), Event::Cancel));
            }
            Running => {
                // Normal completion includes the physical retirement acknowledgement.
                next.push((i, Job::new(Verified, a), Event::Result(a)));
                next.push((i, Job::new(Failed, a), Event::Failure));
                next.push((i, Job::draining(a, Cancelled), Event::Cancel));
                let after = if a < MAX { Waiting } else { Failed };
                let fault = if mutation == Mutation::SkipDrain {
                    Job { phase: Waiting, attempt: a, after_drain: Some(after) }
                } else {
                    Job::draining(a, after)
                };
                next.push((i, fault, Event::Fault));
                if a > 1 {
                    let phase = if mutation == Mutation::Stale { Verified } else { Running };
                    next.push((i, Job::new(phase, a), Event::Result(a - 1)));
                }
            }
            Draining => {
                next.push((i, Job::new(j.after_drain.expect("draining destination"), a), Event::Retire));
                next.push((i, j, Event::Result(a)));
                if j.after_drain != Some(Cancelled) {
                    next.push((i, Job::draining(a, Cancelled), Event::Cancel));
                }
            }
            Verified | Failed | Cancelled | Blocked => {}
        }
    }
    next
}

fn invariant(
    s: &State, t: &State, deps: &Deps, i: usize, event: Event,
) -> Result<(), &'static str> {
    if physical(t) > CAP {
        return Err("physical capacity");
    }
    if t.iter().enumerate().any(|(j, job)| {
        matches!(job.phase, Running | Draining | Verified)
            && deps[j].iter().any(|&p| t[p].phase != Verified)
    }) {
        return Err("dependency");
    }
    if let Event::Result(ticket) = event {
        if t[i].phase == Verified && (s[i].phase != Running || ticket != s[i].attempt) {
            return Err("stale result");
        }
    }
    if event == Event::Retire && s[i].phase != Draining {
        return Err("retire");
    }
    if event == Event::Start && t[i].attempt != s[i].attempt + 1 {
        return Err("attempt");
    }
    if event == Event::Fault && s[i].phase == Running && t[i].phase != Draining {
        return Err("retirement");
    }
    if t.iter().any(|j| j.attempt > MAX) {
        return Err("attempt bound");
    }
    Ok(())
}

fn explore(mutation: Mutation) -> Result<Counts, &'static str> {
    let mut counts = Counts::default();
    for mask in 0..8 {
        let deps = graph(mask);
        let start = [Job::new(Waiting, 0); N];
        let mut queue = VecDeque::from([start]);
        let mut seen = HashSet::from([start]);
        while let Some(s) = queue.pop_front() {
            let mut nonself = false;
            for (i, job, event) in successors(s, &deps, mutation) {
                let mut t = s;
                t[i] = job;
                normalize(&mut t, &deps);
                counts.transitions += 1;
                invariant(&s, &t, &deps, i, event)?;
                nonself |= t != s;
                if seen.insert(t) {
                    queue.push_back(t);
                }
            }
            if !nonself {
                if s.iter().any(|j| matches!(j.phase, Waiting | Running | Draining)) {
                    return Err("nonterminal stuck");
                }
                counts.terminal += 1;
            }
        }
        counts.states += seen.len();
    }
    Ok(counts)
}

#[test]
fn finite_retry_and_cancel_model() {
    assert_eq!(explore(Mutation::None), Ok(Counts {
        states: 7011, transitions: 25325, terminal: 1219,
    }));
}

#[test]
fn draining_workers_still_consume_capacity() {
    assert_eq!(explore(Mutation::EarlyRelease), Err("physical capacity"));
}

#[test]
fn retry_requires_physical_retirement() {
    assert_eq!(explore(Mutation::SkipDrain), Err("retirement"));
}

#[test]
fn old_attempt_cannot_publish_result() {
    assert_eq!(explore(Mutation::Stale), Err("stale result"));
}

fn progress_rank(s: &State) -> usize {
    s.iter()
        .map(|job| {
            let attempt = usize::from(job.attempt);
            match job.phase {
                Waiting => 4 * attempt,
                Running => 4 * (attempt - 1) + 1,
                Draining => {
                    4 * (attempt - 1) + 2 + usize::from(job.after_drain == Some(Cancelled))
                }
                Verified | Failed | Cancelled | Blocked => 4 * usize::from(MAX) + 1,
            }
        })
        .sum()
}

fn assert_failure_closure(s: &State, deps: &Deps) {
    // Independent fixed-point reachability from final failure/cancellation.
    let mut affected: HashSet<usize> = (0..N)
        .filter(|&i| matches!(s[i].phase, Failed | Cancelled))
        .collect();
    loop {
        let next: HashSet<usize> = (0..N)
            .filter(|&i| affected.contains(&i) || deps[i].iter().any(|p| affected.contains(p)))
            .collect();
        if next == affected {
            break;
        }
        affected = next;
    }
    for (i, job) in s.iter().enumerate() {
        assert_eq!(
            job.phase == Blocked,
            affected.contains(&i) && !matches!(job.phase, Failed | Cancelled)
        );
        assert_eq!(job.after_drain.is_some(), job.phase == Draining);
    }
}

#[test]
fn retry_progress_modulo_duplicate_results() {
    let bound = N * (4 * usize::from(MAX) + 1);
    let mut counts = Counts::default();
    let mut ignored = 0;
    for mask in 0..8 {
        let deps = graph(mask);
        let initial = [Job::new(Waiting, 0); N];
        let mut seen = HashSet::from([initial]);
        let mut queue = VecDeque::from([initial]);
        while let Some(s) = queue.pop_front() {
            assert_failure_closure(&s, &deps);
            let mut nonself = false;
            for (i, job, event) in successors(s, &deps, Mutation::None) {
                let mut t = s;
                t[i] = job;
                normalize(&mut t, &deps);
                counts.transitions += 1;
                if t == s {
                    assert!(matches!(event, Event::Result(_)));
                    ignored += 1;
                } else {
                    nonself = true;
                    assert!(progress_rank(&t) > progress_rank(&s));
                    assert!(progress_rank(&t) <= bound);
                }
                if seen.insert(t) {
                    queue.push_back(t);
                }
            }
            if !nonself {
                assert_eq!(progress_rank(&s), bound);
                counts.terminal += 1;
            }
        }
        counts.states += seen.len();
    }
    assert_eq!(counts, Counts {
        states: 7011, transitions: 25325, terminal: 1219,
    });
    assert!(ignored > 0);
    println!("RETRY_RANK_PASS bound={bound} ignored_results={ignored}");
}
