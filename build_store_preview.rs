//! Abstract single-recipe store oracle. No filesystem or trusted verifier.
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
struct State {
    ledger: u8,
    object: u8,
    lease: u8,
    stages: [u8; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mutation {
    None,
    Unverified,
    Overwrite,
    Gc,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    Stage,
    Verify,
    Abort,
    Publish(usize),
    Conflict,
    Acquire,
    Release,
    Gc,
    Recover,
}

fn with_stage(s: State, worker: usize, value: u8) -> State {
    let mut stages = s.stages;
    stages[worker] = value;
    State { stages, ..s }
}

fn successors(s: State, mutation: Mutation) -> Vec<(State, Event)> {
    let mut next = Vec::new();
    for w in 0..2 {
        let phase = s.stages[w];
        if phase == 0 {
            next.push((with_stage(s, w, 1), Event::Stage));
        }
        if phase == 1 {
            next.push((with_stage(s, w, 2), Event::Verify));
        }
        if phase != 0 {
            next.push((with_stage(s, w, 0), Event::Abort));
        }
        if phase == 2 || (mutation == Mutation::Unverified && phase == 1) {
            let digest = w as u8 + 1;
            let cleared = with_stage(s, w, 0);
            if s.ledger == 0 || s.ledger == digest || mutation == Mutation::Overwrite {
                next.push((
                    State { ledger: digest, object: digest, ..cleared },
                    Event::Publish(w),
                ));
            } else {
                next.push((cleared, Event::Conflict));
            }
        }
    }
    if s.lease == 0 && s.object != 0 {
        next.push((State { lease: s.object, ..s }, Event::Acquire));
    }
    if s.lease != 0 {
        next.push((State { lease: 0, ..s }, Event::Release));
    }
    if s.object != 0 && (s.lease == 0 || mutation == Mutation::Gc) {
        next.push((State { object: 0, ..s }, Event::Gc));
    }
    if s.stages.iter().any(|&x| x != 0) {
        next.push((State { stages: [0, 0], ..s }, Event::Recover));
    }
    next
}

fn check(s: State, t: State, event: Event) -> Result<(), &'static str> {
    if t.object != 0 && t.object != t.ledger {
        return Err("object identity");
    }
    if t.lease != 0 && t.lease != t.object {
        return Err("leased object");
    }
    if s.ledger != 0 && s.ledger != t.ledger {
        return Err("conflicting publication");
    }
    if let Event::Publish(w) = event {
        if s.stages[w] != 2 {
            return Err("unverified publication");
        }
    }
    Ok(())
}

fn explore(mutation: Mutation) -> Result<(usize, usize), &'static str> {
    let start = State { ledger: 0, object: 0, lease: 0, stages: [0, 0] };
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut transitions = 0;
    while let Some(s) = queue.pop_front() {
        for (t, event) in successors(s, mutation) {
            transitions += 1;
            check(s, t, event)?;
            if seen.insert(t) {
                queue.push_back(t);
            }
        }
    }
    Ok((seen.len(), transitions))
}

#[test]
fn exhaustive_publication_lease_model() {
    assert_eq!(explore(Mutation::None), Ok((63, 320)));
}

#[test]
fn unverified_stage_cannot_publish() {
    assert_eq!(explore(Mutation::Unverified), Err("unverified publication"));
}

#[test]
fn conflicting_rebuild_cannot_overwrite_even_after_gc() {
    assert_eq!(explore(Mutation::Overwrite), Err("conflicting publication"));
}

#[test]
fn garbage_collection_cannot_remove_leased_object() {
    assert_eq!(explore(Mutation::Gc), Err("leased object"));
}
