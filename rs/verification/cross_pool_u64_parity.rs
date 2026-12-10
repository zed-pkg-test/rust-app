// Common C++/Java boundary corpus; independent u128 arithmetic oracle.
#[path = "../src/multi_pool_reservation_ledger_v1.rs"]
mod ledger;
use ledger::{Ledger, LedgerError};

fn main() {
    let vals = [0, 1, u64::MAX - 1, u64::MAX];
    let mut cases = 0;
    let mut accepted = 0;
    let mut denied = 0;
    let mut zero = 0;
    for a in vals {
        for b in vals {
            for c in vals {
                let cap = [a, b, c];
                for mask in 0..8 {
                    let peer = std::array::from_fn(|p| if mask & (1 << p) != 0 { cap[p] } else { 0 });
                    for code in 0..125 {
                        let l = Ledger::<3, 2>::new(cap);
                        let p = l.reserve(peer.map(Some)).expect("peer");
                        let mut x = code;
                        let req: [Option<u64>; 3] = std::array::from_fn(|_| {
                            let digit = x % 5;
                            x /= 5;
                            if digit == 0 { None } else { Some(vals[digit - 1]) }
                        });
                        let sums: [u128; 3] = std::array::from_fn(|i| u128::from(peer[i]) + u128::from(req[i].unwrap_or(0)));
                        let any = req.iter().any(Option::is_some);
                        let fit = (0..3).all(|i| sums[i] <= u128::from(cap[i]));
                        let r = l.reserve(req);
                        assert_eq!(r.is_ok(), any && fit, "cross-pool parity");
                        match r {
                            Ok(r) => {
                                accepted += 1;
                                let expect = sums.map(|x| u64::try_from(x).unwrap());
                                if expect == peer { zero += 1; }
                                assert_eq!(l.used(), Ok(expect), "cross-pool parity");
                                assert_eq!(l.reserve([Some(0); 3]).unwrap_err(), LedgerError::Exhausted, "cross-pool parity");
                                assert_eq!(l.used(), Ok(expect), "cross-pool parity");
                                assert_eq!(l.acknowledge_reclaim(&r), Ok(()), "cross-pool parity");
                                assert_eq!(l.acknowledge_reclaim(&r), Err(LedgerError::InvalidReceipt), "cross-pool parity");
                            }
                            Err(e) => {
                                denied += 1;
                                assert_eq!(e, if any { LedgerError::Exhausted } else { LedgerError::EmptySelection }, "cross-pool parity");
                                assert_eq!(l.used(), Ok(peer), "cross-pool parity");
                            }
                        }
                        assert_eq!(l.used(), Ok(peer), "cross-pool parity");
                        assert_eq!(l.acknowledge_reclaim(&p), Ok(()), "cross-pool parity");
                        assert_eq!(l.used(), Ok([0; 3]), "cross-pool parity");
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!((cases, accepted, denied, zero), (64000, 10136, 53864, 3584));
    println!("RUST_CROSS_POOL_PASS cases={cases} accepted={accepted} denied={denied} zero_admissions={zero}");
}
