//! Independent host reference, not production supervisor or guest execution.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Pending, Accepted, Running, Converged, Failed }

fn parse_sequence(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 20 || text.starts_with('0')
        || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn admit(auth: bool, expected: [u128; 4], observed: [u128; 4],
         current: State, report: State, previous: u64, wire: &str) -> u8 {
    if !auth || expected.contains(&0) || expected != observed { return 0; }
    let Some(sequence) = parse_sequence(wire) else { return 0; };
    if sequence == previous && current == report
        && matches!(current, State::Running | State::Converged | State::Failed) {
        return 2;
    }
    if sequence > previous && matches!((current, report),
        (State::Accepted, State::Running | State::Converged | State::Failed)
        | (State::Running, State::Converged | State::Failed)) { 1 } else { 0 }
}

fn main() {
    let states = [State::Pending, State::Accepted, State::Running, State::Converged, State::Failed];
    let sequences = [0, 1, 2, (1_u64<<53)-1, 1_u64<<53, (1_u64<<53)+1,
        (1_u64<<63)-1, 1_u64<<63, u64::MAX];
    let identity = [1, 2, 3, 4];
    let mut variants = [identity; 5];
    for i in 0..4 { variants[i+1][i] = 5; }
    let mut counts = [0_usize; 3];
    for (a, current) in states.iter().enumerate() {
        for (b, report) in states.iter().enumerate() {
            for auth in [false, true] {
                for (v, observed) in variants.iter().enumerate() {
                    for (i, previous) in sequences.iter().enumerate() {
                        for (j, sequence) in sequences.iter().enumerate() {
                            let want = if !auth || v != 0 || j == 0 { 0 }
                                else if i == j && a == b && a >= 2 { 2 }
                                else if j > i && ((a == 1 && b >= 2) || (a == 2 && b >= 3)) { 1 }
                                else { 0 };
                            let got = admit(auth, identity, *observed, *current, *report,
                                *previous, &sequence.to_string());
                            assert_eq!(got, want);
                            counts[usize::from(got)] += 1;
                        }
                    }
                }
            }
        }
    }
    for bad in ["", "0", "01", "+1", "-1", " 1", "1\n", "1e3", "١", "18446744073709551616"] {
        assert_eq!(parse_sequence(bad), None);
    }
    assert_eq!(parse_sequence("18446744073709551615"), Some(u64::MAX));
    for field in 0..4 {
        let mut nil = identity;
        nil[field] = 0;
        assert_eq!(admit(true, nil, nil, State::Accepted, State::Converged, 0, "1"), 0);
    }
    println!("{} cases: {} advances, {} read-only replays, {} rejected; 14 invalid controls",
        counts.iter().sum::<usize>(), counts[1], counts[2], counts[0]);
}
