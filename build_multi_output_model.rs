//! Finite multi-output publication ordering oracle, not a filesystem proof.
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct State {
    written: u8,
    stable: u8,
    manifest: u8,
    visible: bool,
    committed: bool,
    open: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mutation {
    None,
    Partial,
    Early,
    Recover,
}

fn successors(s: State, m: Mutation) -> Vec<State> {
    let mut next = Vec::new();
    for bit in [1, 2] {
        if s.written & bit == 0 {
            next.push(State { written: s.written | bit, ..s });
        }
        if s.written & bit != 0 && s.stable & bit == 0 {
            next.push(State { stable: s.stable | bit, ..s });
        }
    }
    if s.manifest == 0 && s.written == 3 {
        next.push(State { manifest: 1, ..s });
    }
    if s.manifest == 1 {
        next.push(State { manifest: 2, ..s });
    }
    if !s.visible && s.manifest == 2 && (s.stable == 3 || m == Mutation::Partial) {
        next.push(State { visible: true, ..s });
    }
    if s.visible && !s.committed {
        next.push(State { committed: true, ..s });
    }
    if !s.open && (s.committed || (m == Mutation::Early && s.visible)) {
        next.push(State { open: true, ..s });
    }
    // An unacknowledged rename may survive OR disappear after a crash.
    // Recovery starts closed and must revalidate and sync before admission.
    let crash = State {
        written: s.stable,
        manifest: if s.manifest == 2 { 2 } else { 0 },
        open: false,
        ..s
    };
    if s.committed {
        next.push(crash);
    } else {
        next.push(State { visible: false, ..crash });
        if s.visible {
            next.push(State { visible: true, open: m == Mutation::Recover, ..crash });
        }
    }
    next
}

fn check(s: State, t: State) -> Result<(), &'static str> {
    if t.stable & !t.written != 0 {
        return Err("stable subset");
    }
    if t.visible && (t.manifest != 2 || t.stable != 3) {
        return Err("partial publication");
    }
    if t.committed && !t.visible {
        return Err("lost committed pointer");
    }
    if t.open && (!t.committed || !t.visible || t.stable != 3 || t.manifest != 2) {
        return Err("early reader");
    }
    if s.committed && !t.committed {
        return Err("lost commit");
    }
    Ok(())
}

fn explore(m: Mutation) -> Result<(usize, usize), &'static str> {
    let start = State { written: 0, stable: 0, manifest: 0, visible: false, committed: false, open: false };
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut transitions = 0;
    while let Some(s) = queue.pop_front() {
        for t in successors(s, m) {
            transitions += 1;
            check(s, t)?;
            if seen.insert(t) {
                queue.push_back(t);
            }
        }
    }
    Ok((seen.len(), transitions))
}

#[test]
fn finite_crash_ordering() {
    assert_eq!(explore(Mutation::None), Ok((25, 65)));
}

#[test]
fn partial_output_mutation() {
    assert_eq!(explore(Mutation::Partial), Err("partial publication"));
}

#[test]
fn premature_unlock_mutation() {
    assert_eq!(explore(Mutation::Early), Err("early reader"));
}

#[test]
fn premature_recovery_mutation() {
    assert_eq!(explore(Mutation::Recover), Err("early reader"));
}
