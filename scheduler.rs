//! Bounded build scheduling oracle, NOT a production executor.
//! All 64 forward-edge DAGs on four topologically numbered nodes, two slots.
//! Verified completion is an abstract event, not an artifact trust decision.
use std::collections::{HashSet, VecDeque};

const N: usize = 4;
const CAPACITY: usize = 2;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Job {
    Waiting,
    Running,
    Verified,
    Failed,
    Blocked,
}
use Job::{Blocked, Failed, Running, Verified, Waiting};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mutation {
    None,
    Early,
    Unverified,
    NoBlock,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    Start,
    VerifiedCompletion,
    FailedCompletion,
}

#[derive(Debug, Default, Eq, PartialEq)]
struct Counts {
    states: usize,
    transitions: usize,
    terminal: usize,
}

type State = [Job; N];
type Deps = [Vec<usize>; N];

fn graph(mask: usize) -> Deps {
    let mut deps: Deps = std::array::from_fn(|_| Vec::new());
    let mut bit = 0;
    for (j, parents) in deps.iter_mut().enumerate() {
        for i in 0..j {
            if mask & (1 << bit) != 0 {
                parents.push(i);
            }
            bit += 1;
        }
    }
    deps
}

fn normalize(state: &mut State, deps: &Deps, mutation: Mutation) {
    if mutation == Mutation::NoBlock {
        return;
    }
    // Topologically numbered nodes: a single forward pass propagates failure.
    for i in 0..N {
        if state[i] == Waiting && deps[i].iter().any(|&p| matches!(state[p], Failed | Blocked)) {
            state[i] = Blocked;
        }
    }
}

fn invariant(state: &State, deps: &Deps, event: Event, job: usize) -> Result<(), &'static str> {
    if state.iter().filter(|&&x| x == Running).count() > CAPACITY {
        return Err("capacity");
    }
    for i in 0..N {
        if matches!(state[i], Running | Verified) && !deps[i].iter().all(|&p| state[p] == Verified) {
            return Err("dependency");
        }
        if state[i] == Blocked && !deps[i].iter().any(|&p| matches!(state[p], Failed | Blocked)) {
            return Err("blocked");
        }
    }
    if event == Event::FailedCompletion && state[job] == Verified {
        return Err("verification");
    }
    Ok(())
}

fn successors(s: State, deps: &Deps, mutation: Mutation) -> Vec<(State, Event, usize)> {
    let mut next = Vec::new();
    let running = s.iter().filter(|&&x| x == Running).count();
    for (i, &job) in s.iter().enumerate() {
        if job == Waiting
            && running < CAPACITY
            && (mutation == Mutation::Early || deps[i].iter().all(|&p| s[p] == Verified))
        {
            let mut t = s;
            t[i] = Running;
            next.push((t, Event::Start, i));
        }
        if job == Running {
            let mut t = s;
            t[i] = Verified;
            next.push((t, Event::VerifiedCompletion, i));
            t[i] = if mutation == Mutation::Unverified { Verified } else { Failed };
            next.push((t, Event::FailedCompletion, i));
        }
    }
    next
}

fn explore(mutation: Mutation) -> Result<Counts, &'static str> {
    let mut counts = Counts::default();
    for mask in 0..64 {
        let deps = graph(mask);
        let start = [Waiting; N];
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(s) = queue.pop_front() {
            let next = successors(s, &deps, mutation);
            if next.is_empty() {
                if s.iter().any(|j| matches!(j, Waiting | Running)) {
                    return Err("deadlock");
                }
                counts.terminal += 1;
            }
            for (mut t, event, job) in next {
                counts.transitions += 1;
                normalize(&mut t, &deps, mutation);
                invariant(&t, &deps, event, job)?;
                if seen.insert(t) {
                    queue.push_back(t);
                }
            }
        }
        counts.states += seen.len();
    }
    Ok(counts)
}

#[test]
fn exhaustive_small_dags() {
    assert_eq!(
        explore(Mutation::None),
        Ok(Counts {
            states: 3029,
            transitions: 5778,
            terminal: 508,
        })
    );
}

#[test]
fn mutation_starts_before_dependency_verified() {
    assert_eq!(explore(Mutation::Early), Err("dependency"));
}

#[test]
fn mutation_accepts_failed_verification() {
    assert_eq!(explore(Mutation::Unverified), Err("verification"));
}

#[test]
fn mutation_leaves_dependents_stuck() {
    assert_eq!(explore(Mutation::NoBlock), Err("deadlock"));
}

fn lifecycle_rank(state: &State) -> usize {
    state
        .iter()
        .map(|job| match job {
            Waiting => 0,
            Running => 1,
            Verified | Failed | Blocked => 2,
        })
        .sum()
}

fn assert_exact_failure_closure(state: &State, deps: &Deps) {
    // Independent fixed-point reachability, not the scheduler's single
    // topological normalization pass.
    let mut reachable: HashSet<usize> = (0..N).filter(|&i| state[i] == Failed).collect();
    loop {
        let next: HashSet<usize> = (0..N)
            .filter(|&i| reachable.contains(&i) || deps[i].iter().any(|p| reachable.contains(p)))
            .collect();
        if next == reachable {
            break;
        }
        reachable = next;
    }
    for (i, job) in state.iter().enumerate() {
        assert_eq!(*job == Blocked, reachable.contains(&i) && *job != Failed);
    }
}

#[test]
fn exhaustive_failure_closure_and_termination_rank() {
    let mut counts = Counts::default();
    for mask in 0..64 {
        let deps = graph(mask);
        let initial = [Waiting; N];
        let mut seen = HashSet::from([initial]);
        let mut queue = VecDeque::from([initial]);
        while let Some(state) = queue.pop_front() {
            assert_exact_failure_closure(&state, &deps);
            let transitions = successors(state, &deps, Mutation::None);
            if transitions.is_empty() {
                assert_eq!(lifecycle_rank(&state), 2 * N);
                counts.terminal += 1;
            }
            for (mut next, _, _) in transitions {
                normalize(&mut next, &deps, Mutation::None);
                assert!(lifecycle_rank(&state) < lifecycle_rank(&next));
                assert!(lifecycle_rank(&next) <= 2 * N);
                counts.transitions += 1;
                if seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        counts.states += seen.len();
    }
    assert_eq!(
        counts,
        Counts {
            states: 3029,
            transitions: 5778,
            terminal: 508,
        }
    );
}
