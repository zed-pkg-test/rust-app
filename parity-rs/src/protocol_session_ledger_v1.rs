//! Host-only session authority ledger. Not connected to compiler or mailbox.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub from: String,
    pub request: String,
    pub to: String,
    pub reply: String,
}
#[derive(Debug)]
pub struct Handle {
    session: u64,
    generation: u64,
    state: String,
}
impl Handle {
    pub fn state(&self) -> &str { &self.state }
}
#[derive(Debug)]
pub struct Pending {
    session: u64,
    generation: u64,
    ordinal: u64,
    rule: Rule,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase { Prepared, Admitted, Committed }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cancellation { Rejected, NotAdmitted, OutcomeUnknown, Committed }
enum Authority {
    Owned(Arc<Handle>),
    Pending(Arc<Pending>, Phase),
}
struct Slot {
    ordinal: u64,
    authority: Authority,
}
struct Inner {
    generation: u64,
    last_session: u64,
    retired: bool,
    slots: BTreeMap<u64, Slot>,
}
/// Arc copies do not duplicate authority: every operation validates allocation
/// identity under a single lock. Reply names are trusted host descriptors,
/// not authentication or compiler-resolved nominal types.
pub struct Ledger {
    initial: String,
    terminal: String,
    capacity: usize,
    limit: u64,
    rules: BTreeMap<(String, String), Rule>,
    inner: Mutex<Inner>,
}
impl Ledger {
    pub fn new(initial: &str, terminal: &str, capacity: usize, limit: u64,
               graph: Vec<Rule>) -> Result<Self, &'static str> {
        if initial.is_empty() || terminal.is_empty() || initial == terminal ||
           capacity == 0 || capacity > 256 || limit == 0 || graph.len() > 256 {
            return Err("invalid bounds");
        }
        let mut rules = BTreeMap::new();
        for r in graph {
            if r.from.is_empty() || r.request.is_empty() || r.to.is_empty() ||
               r.reply.is_empty() || r.from == terminal {
                return Err("invalid transition");
            }
            if rules.insert((r.from.clone(), r.request.clone()), r).is_some() {
                return Err("duplicate transition");
            }
        }
        Ok(Self {
            initial: initial.into(), terminal: terminal.into(), capacity, limit, rules,
            inner: Mutex::new(Inner { generation: 1, last_session: 0,
                retired: false, slots: BTreeMap::new() }),
        })
    }
    // A poisoned mutex is fail-closed; never recover possibly invalid authority.
    pub fn open(&self) -> Option<Arc<Handle>> {
        let mut i = self.inner.lock().ok()?;
        if i.retired || i.slots.len() >= self.capacity || i.last_session >= self.limit {
            return None;
        }
        let session = i.last_session.checked_add(1)?;
        let h = Arc::new(Handle { session, generation: i.generation, state: self.initial.clone() });
        i.slots.insert(session, Slot { ordinal: 0, authority: Authority::Owned(h.clone()) });
        i.last_session = session;
        Some(h)
    }
    fn owns(i: &Inner, h: &Arc<Handle>) -> bool {
        !i.retired && h.generation == i.generation &&
            matches!(i.slots.get(&h.session), Some(Slot {authority: Authority::Owned(current), ..})
                if Arc::ptr_eq(h, current))
    }
    fn pending_phase(i: &Inner, p: &Arc<Pending>) -> Option<Phase> {
        if i.retired || p.generation != i.generation { return None; }
        let s = i.slots.get(&p.session)?;
        match &s.authority {
            Authority::Pending(current, phase) if s.ordinal == p.ordinal && Arc::ptr_eq(current, p) => Some(*phase),
            _ => None,
        }
    }
    pub fn prepare(&self, h: &Arc<Handle>, request: &str) -> Option<Arc<Pending>> {
        let mut i = self.inner.lock().ok()?;
        if !Self::owns(&i, h) { return None; }
        let rule = self.rules.get(&(h.state.clone(), request.to_owned()))?.clone();
        let ordinal = i.slots.get(&h.session)?.ordinal;
        if ordinal >= self.limit { i.slots.remove(&h.session); return None; }
        let ordinal = ordinal.checked_add(1)?;
        let p = Arc::new(Pending {session: h.session, generation: i.generation, ordinal, rule});
        let s = i.slots.get_mut(&h.session)?;
        s.ordinal = ordinal;
        s.authority = Authority::Pending(p.clone(), Phase::Prepared);
        Some(p)
    }
    fn advance(&self, p: &Arc<Pending>, from: Phase, to: Phase) -> bool {
        let Ok(mut i) = self.inner.lock() else { return false; };
        if Self::pending_phase(&i, p) != Some(from) { return false; }
        if let Some(s) = i.slots.get_mut(&p.session) {
            s.authority = Authority::Pending(p.clone(), to);
            true
        } else { false }
    }
    pub fn admit(&self, p: &Arc<Pending>) -> bool { self.advance(p, Phase::Prepared, Phase::Admitted) }
    pub fn commit(&self, p: &Arc<Pending>) -> bool { self.advance(p, Phase::Admitted, Phase::Committed) }
    pub fn reply(&self, p: &Arc<Pending>, reply_type: &str) -> Option<Arc<Handle>> {
        let mut i = self.inner.lock().ok()?;
        if Self::pending_phase(&i, p) != Some(Phase::Committed) || p.rule.reply != reply_type {
            return None;
        }
        let h = Arc::new(Handle {session: p.session, generation: i.generation, state: p.rule.to.clone()});
        i.slots.get_mut(&p.session)?.authority = Authority::Owned(h.clone());
        Some(h)
    }
    pub fn cancel_outcome(&self, p: &Arc<Pending>) -> Cancellation {
        let Ok(mut i) = self.inner.lock() else { return Cancellation::Rejected; };
        let outcome = match Self::pending_phase(&i, p) {
            None => return Cancellation::Rejected,
            Some(Phase::Prepared) => Cancellation::NotAdmitted,
            Some(Phase::Admitted) => Cancellation::OutcomeUnknown,
            Some(Phase::Committed) => Cancellation::Committed,
        };
        i.slots.remove(&p.session);
        outcome
    }
    pub fn cancel(&self, p: &Arc<Pending>) -> bool { self.cancel_outcome(p) != Cancellation::Rejected }
    pub fn abort(&self, h: &Arc<Handle>) -> bool {
        let Ok(mut i) = self.inner.lock() else { return false; };
        if !Self::owns(&i, h) { return false; }
        i.slots.remove(&h.session);
        true
    }
    pub fn complete(&self, h: &Arc<Handle>) -> bool {
        if h.state != self.terminal { return false; }
        self.abort(h)
    }
    pub fn restart(&self) -> bool {
        let Ok(mut i) = self.inner.lock() else { return false; };
        i.slots.clear();
        if i.retired || i.generation >= self.limit {
            i.retired = true;
            return false;
        }
        i.generation += 1;
        i.last_session = 0;
        true
    }
}

#[cfg(test)]
mod machine_width_boundary_tests {
    use super::*;

    fn ledger(limit: u64) -> Ledger {
        Ledger::new("Start", "End", 1, limit, vec![Rule {
            from: "Start".into(), request: "Read".into(),
            to: "Start".into(), reply: "Read".into(),
        }]).unwrap()
    }

    // Seed reachable counter projections under the ordinary lock. No production
    // setter, unsafe code, or replacement of the actual ledger transitions.
    #[test]
    fn issuance_reaches_last_id_without_refund_or_wrap() {
        for limit in [u64::MAX - 1, u64::MAX] {
            let l = ledger(limit);
            l.inner.lock().unwrap().last_session = limit - 1;
            let h = l.open().unwrap();
            assert_eq!(h.session, limit);
            assert!(l.open().is_none());
            assert!(l.abort(&h));
            assert!(!l.abort(&h) && l.open().is_none());
            assert_eq!(l.inner.lock().unwrap().last_session, limit);
        }
    }

    #[test]
    fn ordinal_exhaustion_retires_only_authorized_valid_edge() {
        for limit in [u64::MAX - 1, u64::MAX] {
            let l = ledger(limit);
            let h = l.open().unwrap();
            l.inner.lock().unwrap().slots.get_mut(&h.session).unwrap().ordinal = limit - 1;
            let p = l.prepare(&h, "Read").unwrap();
            assert_eq!(p.ordinal, limit);
            assert!(l.admit(&p) && l.commit(&p));
            let next = l.reply(&p, "Read").unwrap();
            assert!(l.prepare(&next, "Wrong").is_none() && l.open().is_none());
            assert!(l.prepare(&next, "Read").is_none());
            assert!(!l.abort(&next) && !l.admit(&p) && !l.commit(&p));
            assert_eq!(l.cancel_outcome(&p), Cancellation::Rejected);
            assert!(l.reply(&p, "Read").is_none());
            let fresh = l.open().unwrap();
            assert_eq!(fresh.session, 2);
            assert!(l.abort(&fresh));
        }
    }

    #[test]
    fn final_generation_rejects_stale_authority_and_is_absorbing() {
        for limit in [u64::MAX - 1, u64::MAX] {
            let l = ledger(limit);
            l.inner.lock().unwrap().generation = limit - 1;
            let h = l.open().unwrap();
            let p = l.prepare(&h, "Read").unwrap();
            assert!(l.restart());
            let fresh = l.open().unwrap();
            let q = l.prepare(&fresh, "Read").unwrap();
            assert_eq!(q.generation, limit);
            assert_eq!(q.session, p.session);
            assert_eq!(q.ordinal, p.ordinal);
            assert!(!l.admit(&p) && !l.commit(&p) && !l.cancel(&p));
            assert!(l.reply(&p, "Read").is_none());
            assert!(l.admit(&q) && l.commit(&q));
            assert!(!l.restart() && !l.restart() && l.open().is_none());
            assert!(l.reply(&q, "Read").is_none() && !l.cancel(&q));
            let i = l.inner.lock().unwrap();
            assert!(i.retired && i.slots.is_empty());
            assert_eq!(i.generation, limit);
        }
    }
}
