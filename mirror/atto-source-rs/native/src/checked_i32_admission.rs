//! Conservative full-domain admission for the validated single-function i32 profile.
//! All intermediate ranges are exact mathematical i64 bounds on i32 operands.
//! No unchecked emission, effect certificate or relational completeness claim.
use crate::{
    frontend::{Compare, Condition, Expr},
    mir::GuardedI32Module,
};
use std::collections::HashMap;
const MIN: i64 = i32::MIN as i64;
const MAX: i64 = i32::MAX as i64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range {
    lo: i64,
    hi: i64,
}
type Env = HashMap<String, Range>;
type Path = Option<Env>;
fn denied() -> String {
    "E_CHECKED_I32_UNPROVEN: arithmetic may overflow in admitted domain".into()
}
impl Range {
    fn checked(lo: i64, hi: i64) -> Result<Self, String> {
        if lo < MIN || hi > MAX || lo > hi {
            Err(denied())
        } else {
            Ok(Self { lo, hi })
        }
    }
    fn singleton(self) -> Option<i64> {
        (self.lo == self.hi).then_some(self.lo)
    }
    fn hull(self, b: Self) -> Self {
        Self {
            lo: self.lo.min(b.lo),
            hi: self.hi.max(b.hi),
        }
    }
}
fn range(e: &Expr, env: &Env) -> Result<Range, String> {
    match e {
        Expr::Integer(x) => Range::checked(*x, *x),
        Expr::Name(n) => env
            .get(n)
            .copied()
            .ok_or_else(|| "unvalidated i32 name".into()),
        Expr::Call { .. } => Err("guarded i32 calls unsupported".into()),
        Expr::Negate(x) => {
            let a = range(x, env)?;
            Range::checked(-a.hi, -a.lo)
        }
        Expr::Add(x, y) => {
            let a = range(x, env)?;
            let b = range(y, env)?;
            Range::checked(a.lo + b.lo, a.hi + b.hi)
        }
        Expr::Subtract(x, y) => {
            let a = range(x, env)?;
            let b = range(y, env)?;
            Range::checked(a.lo - b.hi, a.hi - b.lo)
        }
        Expr::Multiply(x, y) => {
            let a = range(x, env)?;
            let b = range(y, env)?;
            let p = [a.lo * b.lo, a.lo * b.hi, a.hi * b.lo, a.hi * b.hi];
            Range::checked(*p.iter().min().unwrap(), *p.iter().max().unwrap())
        }
    }
}
fn flip(op: Compare) -> Compare {
    match op {
        Compare::Lt => Compare::Ge,
        Compare::Le => Compare::Gt,
        Compare::Gt => Compare::Le,
        Compare::Ge => Compare::Lt,
        Compare::Eq => Compare::Ne,
        Compare::Ne => Compare::Eq,
    }
}
fn reverse(op: Compare) -> Compare {
    match op {
        Compare::Lt => Compare::Gt,
        Compare::Le => Compare::Ge,
        Compare::Gt => Compare::Lt,
        Compare::Ge => Compare::Le,
        Compare::Eq => Compare::Eq,
        Compare::Ne => Compare::Ne,
    }
}
fn restrict(mut env: Env, name: &str, op: Compare, k: i64) -> Path {
    let r = env.get_mut(name)?;
    match op {
        Compare::Lt => r.hi = r.hi.min(k - 1),
        Compare::Le => r.hi = r.hi.min(k),
        Compare::Gt => r.lo = r.lo.max(k + 1),
        Compare::Ge => r.lo = r.lo.max(k),
        Compare::Eq => {
            r.lo = r.lo.max(k);
            r.hi = r.hi.min(k);
        }
        // A single interval cannot represent an interior hole. Retain it.
        Compare::Ne => {
            if r.lo == k {
                r.lo += 1;
            } else if r.hi == k {
                r.hi -= 1;
            }
        }
    }
    if r.lo > r.hi {
        None
    } else {
        Some(env)
    }
}
fn possible(a: Range, op: Compare, b: Range) -> bool {
    match op {
        Compare::Lt => a.lo < b.hi,
        Compare::Le => a.lo <= b.hi,
        Compare::Gt => a.hi > b.lo,
        Compare::Ge => a.hi >= b.lo,
        Compare::Eq => a.lo <= b.hi && b.lo <= a.hi,
        Compare::Ne => !(a.singleton().is_some() && a.singleton() == b.singleton()),
    }
}
fn atomic(env: &Env, a: &Expr, op: Compare, b: &Expr, ar: Range, br: Range) -> Path {
    if !possible(ar, op, br) {
        return None;
    }
    if let (Expr::Name(n), Some(k)) = (a, br.singleton()) {
        return restrict(env.clone(), n, op, k);
    }
    if let (Some(k), Expr::Name(n)) = (ar.singleton(), b) {
        return restrict(env.clone(), n, reverse(op), k);
    }
    Some(env.clone())
}
fn join(a: Path, b: Path) -> Path {
    match (a, b) {
        (None, p) | (p, None) => p,
        (Some(mut a), Some(b)) => {
            // Both environments originate at the same immutable lexical scope.
            for (n, r) in &mut a {
                *r = r.hull(b[n]);
            }
            Some(a)
        }
    }
}
fn condition(c: &Condition, env: Path) -> Result<(Path, Path), String> {
    let Some(env) = env else {
        return Ok((None, None));
    };
    match c {
        Condition::Compare(op, a, b) => {
            let ar = range(a, &env)?;
            let br = range(b, &env)?;
            Ok((
                atomic(&env, a, *op, b, ar, br),
                atomic(&env, a, flip(*op), b, ar, br),
            ))
        }
        Condition::And(a, b) => {
            let (at, af) = condition(a, Some(env))?;
            let (bt, bf) = condition(b, at)?;
            Ok((bt, join(af, bf)))
        }
        Condition::Or(a, b) => {
            let (at, af) = condition(a, Some(env))?;
            let (bt, bf) = condition(b, af)?;
            Ok((join(at, bt), bf))
        }
    }
}
pub(crate) fn admit(module: &GuardedI32Module) -> Result<(), String> {
    let f = &module.inner().functions[0];
    let mut env = Env::new();
    env.insert(f.params[0].clone(), Range { lo: MIN, hi: MAX });
    // Strict eager locals are checked even when their values are unused.
    for (name, e) in &f.locals {
        let r = range(e, &env)?;
        env.insert(name.clone(), r);
    }
    if let Some(g) = module.guard() {
        let (yes, no) = condition(&g.condition, Some(env))?;
        if let Some(e) = yes {
            range(&g.yes, &e)?;
        }
        if let Some(e) = no {
            range(&f.return_value, &e)?;
        }
    } else {
        range(&f.return_value, &env)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_width_endpoint_refinement() {
        let env = Env::from([("x".into(), Range { lo: MIN, hi: MAX })]);
        assert!(restrict(env.clone(), "x", Compare::Lt, MIN).is_none());
        assert!(restrict(env.clone(), "x", Compare::Gt, MAX).is_none());
        assert_eq!(
            restrict(env.clone(), "x", Compare::Ne, MIN).unwrap()["x"].lo,
            MIN + 1
        );
        assert_eq!(
            restrict(env.clone(), "x", Compare::Ne, MAX).unwrap()["x"].hi,
            MAX - 1
        );
        assert_eq!(
            restrict(env, "x", Compare::Ne, 0).unwrap()["x"],
            Range { lo: MIN, hi: MAX }
        );
    }
    #[test]
    fn finite_atomic_refinement_contains_every_feasible_point() {
        let mut count = 0;
        for lo in -4..=4 {
            for hi in lo..=4 {
                for k in -5..=5 {
                    for op in [
                        Compare::Lt,
                        Compare::Le,
                        Compare::Gt,
                        Compare::Ge,
                        Compare::Eq,
                        Compare::Ne,
                    ] {
                        let env = Env::from([("x".into(), Range { lo, hi })]);
                        let result = restrict(env, "x", op, k);
                        for x in lo..=hi {
                            let holds = match op {
                                Compare::Lt => x < k,
                                Compare::Le => x <= k,
                                Compare::Gt => x > k,
                                Compare::Ge => x >= k,
                                Compare::Eq => x == k,
                                Compare::Ne => x != k,
                            };
                            if holds {
                                let r = result.as_ref().unwrap()["x"];
                                assert!(r.lo <= x && x <= r.hi);
                            }
                            count += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(count, 10890);
    }
}

#[cfg(test)]
mod production_differential {
    use super::*;

    // Independent concrete oracle: no reuse of abstract restrict, possible,
    // flip, reverse, join, or arithmetic transfer helpers.
    fn concrete_cmp(a: i64, op: Compare, b: i64) -> bool {
        match op {
            Compare::Lt => a < b,
            Compare::Le => a <= b,
            Compare::Gt => a > b,
            Compare::Ge => a >= b,
            Compare::Eq => a == b,
            Compare::Ne => a != b,
        }
    }
    fn atom(op: Compare, k: i64, reversed: bool) -> Condition {
        let x = Expr::Name("x".into());
        let k = Expr::Integer(k);
        if reversed {
            Condition::Compare(op, k, x)
        } else {
            Condition::Compare(op, x, k)
        }
    }
    fn concrete_atom(x: i64, op: Compare, k: i64, reversed: bool) -> bool {
        if reversed {
            concrete_cmp(k, op, x)
        } else {
            concrete_cmp(x, op, k)
        }
    }
    #[test]
    fn actual_compound_transfer_contains_selected_concrete_paths() {
        let ops = [
            Compare::Lt,
            Compare::Le,
            Compare::Gt,
            Compare::Ge,
            Compare::Eq,
            Compare::Ne,
        ];
        let ks = [MIN, MIN + 1, -1, 0, 1, MAX - 1, MAX];
        let mut atoms = Vec::new();
        for op in ops {
            for k in ks {
                for reversed in [false, true] {
                    atoms.push((op, k, reversed));
                }
            }
        }
        let mut configs = 0usize;
        let mut points = 0usize;
        for start in [MIN, -2, MAX - 4] {
            for lo in start..=start + 4 {
                for hi in lo..=start + 4 {
                    let env = Env::from([("x".into(), Range { lo, hi })]);
                    for &(a, ak, ar) in &atoms {
                        for &(b, bk, br) in &atoms {
                            for conjunction in [false, true] {
                                let left = Box::new(atom(a, ak, ar));
                                let right = Box::new(atom(b, bk, br));
                                let c = if conjunction {
                                    Condition::And(left, right)
                                } else {
                                    Condition::Or(left, right)
                                };
                                let (yes, no) = condition(&c, Some(env.clone())).unwrap();
                                for e in [&yes, &no].into_iter().flatten() {
                                    let r = e["x"];
                                    assert!(lo <= r.lo && r.lo <= r.hi && r.hi <= hi);
                                }
                                for x in lo..=hi {
                                    let truth = if conjunction {
                                        concrete_atom(x, a, ak, ar) && concrete_atom(x, b, bk, br)
                                    } else {
                                        concrete_atom(x, a, ak, ar) || concrete_atom(x, b, bk, br)
                                    };
                                    let selected = if truth { &yes } else { &no };
                                    let r =
                                        selected.as_ref().expect("feasible path discarded")["x"];
                                    assert!(
                                        r.lo <= x && x <= r.hi,
                                        "concrete value lost: {c:?}, {x}"
                                    );
                                    points += 1;
                                }
                                configs += 1;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(configs, 635040);
        assert_eq!(points, 1481760);
        println!("PRODUCTION_I32_COMPOUND_PASS configs={configs} concrete={points}");
    }

    #[test]
    fn actual_arithmetic_transfer_matches_independent_wide_corner_domain() {
        let sample = [
            MIN,
            MIN + 1,
            -46341,
            -46340,
            -1,
            0,
            1,
            46340,
            46341,
            MAX - 1,
            MAX,
        ];
        let mut intervals = Vec::new();
        for i in 0..sample.len() {
            for j in i..sample.len() {
                intervals.push((i, j));
            }
        }
        let mut configs = 0usize;
        let mut points = 0usize;
        for &(i, j) in &intervals {
            for &(k, l) in &intervals {
                let env = Env::from([
                    (
                        "a".into(),
                        Range {
                            lo: sample[i],
                            hi: sample[j],
                        },
                    ),
                    (
                        "b".into(),
                        Range {
                            lo: sample[k],
                            hi: sample[l],
                        },
                    ),
                ]);
                for op in 0..3 {
                    let a = Box::new(Expr::Name("a".into()));
                    let b = Box::new(Expr::Name("b".into()));
                    let e = match op {
                        0 => Expr::Add(a, b),
                        1 => Expr::Subtract(a, b),
                        _ => Expr::Multiply(a, b),
                    };
                    let mut lo = i128::MAX;
                    let mut hi = i128::MIN;
                    for &x in &sample[i..=j] {
                        for &y in &sample[k..=l] {
                            let (x, y) = (i128::from(x), i128::from(y));
                            let v = match op {
                                0 => x + y,
                                1 => x - y,
                                _ => x * y,
                            };
                            lo = lo.min(v);
                            hi = hi.max(v);
                            points += 1;
                        }
                    }
                    let actual = range(&e, &env);
                    if lo < i128::from(MIN) || hi > i128::from(MAX) {
                        assert!(actual.is_err(), "unsafe arithmetic interval admitted");
                    } else {
                        assert_eq!(
                            actual.unwrap(),
                            Range {
                                lo: lo as i64,
                                hi: hi as i64
                            }
                        );
                    }
                    configs += 1;
                }
            }
        }
        assert_eq!(configs, 13068);
        assert_eq!(points, 245388);
        println!("PRODUCTION_I32_ARITHMETIC_PASS configs={configs} concrete={points}");
    }
}

#[cfg(test)]
mod negation_and_lazy_path_proof {
    use super::*;

    // The i128 oracle is independent of the production i64 interval transfer.
    #[test]
    fn negation_transfer_covers_signed_boundary_intervals() {
        let points = [MIN, MIN + 1, -1, 0, 1, MAX - 1, MAX];
        let mut intervals = 0;
        for (i, &lo) in points.iter().enumerate() {
            for &hi in &points[i..] {
                let env = Env::from([("x".into(), Range { lo, hi })]);
                let expr = Expr::Negate(Box::new(Expr::Name("x".into())));
                let result = range(&expr, &env);
                let low = -i128::from(hi);
                let high = -i128::from(lo);
                if low < i128::from(MIN) || high > i128::from(MAX) {
                    assert!(result.is_err());
                } else {
                    assert_eq!(
                        result.unwrap(),
                        Range {
                            lo: low as i64,
                            hi: high as i64,
                        }
                    );
                }
                intervals += 1;
            }
        }
        assert_eq!(intervals, 28);
    }

    #[test]
    fn nested_lazy_conditions_admit_only_reachable_safe_arithmetic() {
        fn x() -> Expr {
            Expr::Name("x".into())
        }
        fn c(op: Compare, a: Expr, b: Expr) -> Condition {
            Condition::Compare(op, a, b)
        }
        fn inc() -> Expr {
            Expr::Add(Box::new(x()), Box::new(Expr::Integer(1)))
        }
        let full = Env::from([("x".into(), Range { lo: MIN, hi: MAX })]);
        let safe = Condition::And(
            Box::new(c(Compare::Lt, x(), Expr::Integer(MAX))),
            Box::new(Condition::Or(
                Box::new(c(Compare::Eq, x(), Expr::Integer(MIN))),
                Box::new(c(Compare::Gt, inc(), Expr::Integer(0))),
            )),
        );
        let (yes, no) = condition(&safe, Some(full.clone())).unwrap();
        for v in [MIN, MIN + 1, -1, 0, 1, MAX - 1, MAX] {
            let truth = v < MAX && (v == MIN || i128::from(v) + 1 > 0);
            let selected = if truth { &yes } else { &no };
            let r = selected.as_ref().expect("reachable path lost")["x"];
            assert!(r.lo <= v && v <= r.hi);
        }
        let unsafe_order = Condition::And(
            Box::new(c(Compare::Gt, inc(), Expr::Integer(0))),
            Box::new(c(Compare::Lt, x(), Expr::Integer(MAX))),
        );
        assert!(condition(&unsafe_order, Some(full)).is_err());
    }
}
