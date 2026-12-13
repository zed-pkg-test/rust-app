//! Synthetic build-input snapshot lease oracle; no filesystem or resolver.
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct State {
    current: u8,
    available: u8,
    receipt: u8,
    lease: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mutation {
    None,
    CollectLease,
    StaleReceipt,
    AmbientRead,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    Install,
    Collect,
    Verify,
    Acquire,
    Read(u8),
    Release,
}

fn bit(version: u8) -> u8 {
    1 << (version - 1)
}

fn successors(s: State, m: Mutation) -> Vec<(State, Event)> {
    let mut next = Vec::new();
    for version in [1, 2] {
        next.push((
            State {
                current: version,
                available: s.available | bit(version),
                ..s
            },
            Event::Install,
        ));
        if version != s.current
            && s.available & bit(version) != 0
            && (version != s.lease || m == Mutation::CollectLease)
        {
            next.push((
                State {
                    available: s.available & !bit(version),
                    ..s
                },
                Event::Collect,
            ));
        }
    }
    next.push((
        State {
            receipt: s.current,
            ..s
        },
        Event::Verify,
    ));
    if s.lease == 0
        && s.receipt != 0
        && (s.receipt == s.current || m == Mutation::StaleReceipt)
        && s.available & bit(s.receipt) != 0
    {
        next.push((
            State {
                lease: s.receipt,
                ..s
            },
            Event::Acquire,
        ));
    }
    if s.lease != 0 {
        let version = if m == Mutation::AmbientRead {
            s.current
        } else {
            s.lease
        };
        next.push((s, Event::Read(version)));
        next.push((State { lease: 0, ..s }, Event::Release));
    }
    next
}

fn check(s: State, t: State, event: Event) -> Result<(), &'static str> {
    if t.available & bit(t.current) == 0 {
        return Err("current unavailable");
    }
    if t.lease != 0 && t.available & bit(t.lease) == 0 {
        return Err("leased snapshot unavailable");
    }
    if event == Event::Acquire && (s.receipt != s.current || t.lease != s.receipt) {
        return Err("stale receipt admission");
    }
    if let Event::Read(version) = event {
        if version != s.lease {
            return Err("ambient snapshot read");
        }
    }
    Ok(())
}

fn explore(m: Mutation) -> Result<(usize, usize), &'static str> {
    let start = State {
        current: 1,
        available: 1,
        receipt: 0,
        lease: 0,
    };
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut transitions = 0;
    while let Some(s) = queue.pop_front() {
        for (t, event) in successors(s, m) {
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
fn exhaustive_snapshot_lifetime() {
    assert_eq!(explore(Mutation::None), Ok((24, 110)));
}

#[test]
fn stale_receipt_is_not_admissible() {
    assert_eq!(
        explore(Mutation::StaleReceipt),
        Err("stale receipt admission")
    );
}

#[test]
fn leased_input_cannot_be_collected() {
    assert_eq!(
        explore(Mutation::CollectLease),
        Err("leased snapshot unavailable")
    );
}

#[test]
fn build_cannot_read_ambient_install_generation() {
    assert_eq!(explore(Mutation::AmbientRead), Err("ambient snapshot read"));
}
