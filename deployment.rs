// Standalone bounded reference model, not production storage or distributed deployment.
// Run: rustc --test deployment-generation-model-v1.rs -o /tmp/atto-generation-model
//      /tmp/atto-generation-model
use std::collections::{HashSet, VecDeque};
const N: usize = 3;
const LIMIT: i8 = 3;
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct State { present: u8, retained: u8, active: usize, epoch: i8, staged: [i8; N] }
fn bit(i: usize) -> u8 { 1 << i }
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mutation { None, Stale, Gc }
fn explore(mutation: Mutation) -> Result<(usize, usize), &'static str> {
    let start = State { present: 1, retained: 1, active: 0, epoch: 0, staged: [-1; N] };
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut transitions = 0;
    while let Some(s) = queue.pop_front() {
        let mut check = |t: State, commit: Option<usize>| -> Result<(), &'static str> {
            transitions += 1;
            let mut protected = t.retained | bit(t.active);
            for i in 0..N { if t.staged[i] >= 0 { protected |= bit(i); } }
            if t.present & protected != protected || t.retained & bit(t.active) == 0 { return Err("protected closure"); }
            if let Some(i) = commit {
                if s.staged[i] != s.epoch || t.epoch != s.epoch + 1 { return Err("stale commit"); }
            }
            if seen.insert(t) { queue.push_back(t); }
            Ok(())
        };
        for i in 0..N {
            let b = bit(i);
            // Publication abstracts an already-verified immutable artifact.
            check(State { present: s.present | b, ..s }, None)?;
            if s.present & b != 0 && s.staged[i] == -1 {
                let mut staged = s.staged; staged[i] = s.epoch;
                check(State { staged, ..s }, None)?;
            }
            if s.staged[i] >= 0 {
                let mut staged = s.staged; staged[i] = -1;
                check(State { staged, ..s }, None)?;
                if s.epoch < LIMIT && (mutation == Mutation::Stale || s.staged[i] == s.epoch) {
                    check(State { staged, active: i, epoch: s.epoch + 1, retained: s.retained | b, ..s }, Some(i))?;
                }
            }
            if i != s.active { check(State { retained: s.retained & !b, ..s }, None)?; }
            if s.retained & b == 0 && i != s.active && (mutation == Mutation::Gc || s.staged[i] < 0) {
                check(State { present: s.present & !b, ..s }, None)?;
            }
        }
    }
    Ok((seen.len(), transitions))
}
#[test]
fn reachable_state_invariants() { assert_eq!(explore(Mutation::None), Ok((1198, 10436))); }
#[test]
fn detects_missing_epoch_fence() { assert_eq!(explore(Mutation::Stale), Err("stale commit")); }
#[test]
fn detects_gc_without_stage_lease() { assert_eq!(explore(Mutation::Gc), Err("protected closure")); }
