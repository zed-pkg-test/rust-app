//! Host-only lifetime receipt ledger. This is not an I/O completion oracle.
//! A trusted broker must register before submission and acknowledge only after
//! the physical operation terminates. Dropping a receipt does not release it.
#![allow(dead_code)]

use std::{collections::HashMap, sync::Arc};

pub(crate) const MAX_EXTERNAL_COMPLETIONS: usize = 1024;

#[derive(Clone, Debug)]
pub(crate) struct ExternalCompletion {
    generation: u64,
    operation: u64,
    serial: u64,
    identity: Arc<()>,
}

pub(crate) struct CompletionLedger {
    generation: u64,
    limit: usize,
    // Retain one identity for the lifetime of the ledger; receipts clone it.
    identity: Arc<()>,
    next_serial: u64,
    pending: HashMap<u64, u64>,
}

impl CompletionLedger {
    pub(crate) fn new(generation: u64, limit: usize) -> Result<Self, &'static str> {
        if generation == 0 || !(1..=MAX_EXTERNAL_COMPLETIONS).contains(&limit) {
            return Err("invalid completion ledger limits");
        }
        let mut pending = HashMap::new();
        pending.try_reserve(limit).map_err(|_| "external completion allocation failed")?;
        Ok(Self { generation, limit, identity: Arc::new(()), next_serial: 1, pending })
    }

    pub(crate) fn register(&mut self, operation: u64) -> Result<ExternalCompletion, &'static str> {
        if operation == 0 || self.pending.contains_key(&operation) {
            return Err("invalid or duplicate completion operation");
        }
        if self.pending.len() >= self.limit {
            return Err("external completion capacity exhausted");
        }
        let serial = self.next_serial;
        let next = serial.checked_add(1).ok_or("external completion identity exhausted")?;
        let receipt = ExternalCompletion { generation: self.generation, operation,
            serial, identity: Arc::clone(&self.identity) };
        self.pending.insert(operation, serial);
        self.next_serial = next;
        Ok(receipt)
    }

    pub(crate) fn complete(&mut self, receipt: &ExternalCompletion) -> Result<(), &'static str> {
        if receipt.generation != self.generation ||
            !Arc::ptr_eq(&self.identity, &receipt.identity) ||
            self.pending.get(&receipt.operation) != Some(&receipt.serial) {
            return Err("stale, foreign or consumed completion receipt");
        }
        self.pending.remove(&receipt.operation);
        Ok(())
    }

    pub(crate) fn is_empty(&self) -> bool { self.pending.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_duplicate_and_denial_preserve_pending_owners() {
        assert!(CompletionLedger::new(0, 1).is_err());
        assert!(CompletionLedger::new(1, 0).is_err());
        assert!(CompletionLedger::new(1, MAX_EXTERNAL_COMPLETIONS + 1).is_err());
        let mut l = CompletionLedger::new(7, 2).unwrap();
        assert!(l.register(0).is_err());
        let a = l.register(1).unwrap();
        assert!(l.register(1).is_err());
        let b = l.register(2).unwrap();
        assert!(l.register(3).is_err());
        assert_eq!(l.pending.len(), 2);
        l.complete(&a).unwrap();
        let c = l.register(3).unwrap();
        l.complete(&b).unwrap();
        l.complete(&c).unwrap();
        assert!(l.is_empty());
    }

    #[test]
    fn receipt_is_generation_and_instance_fenced_even_after_id_reuse() {
        let mut l = CompletionLedger::new(7, 2).unwrap();
        let mut peer = CompletionLedger::new(7, 2).unwrap();
        let mut successor = CompletionLedger::new(8, 2).unwrap();
        let a = l.register(1).unwrap();
        let other = peer.register(1).unwrap();
        let newer = successor.register(1).unwrap();
        assert!(l.complete(&other).is_err());
        assert!(l.complete(&newer).is_err());
        assert!(peer.complete(&a).is_err());
        assert!(successor.complete(&a).is_err());
        l.complete(&a).unwrap();
        let replacement = l.register(1).unwrap();
        assert!(l.complete(&a).is_err());
        assert!(!l.is_empty());
        l.complete(&replacement).unwrap();
        assert!(l.complete(&replacement).is_err());
        assert!(l.is_empty());
        assert!(!peer.is_empty());
        assert!(!successor.is_empty());
    }

    #[test]
    fn lost_receipt_does_not_implicitly_release_physical_owner() {
        let mut l = CompletionLedger::new(7, 1).unwrap();
        let a = l.register(1).unwrap();
        let callback = a.clone();
        drop(a);
        assert!(!l.is_empty());
        assert!(l.register(2).is_err());
        l.complete(&callback).unwrap();
        assert!(l.is_empty());
    }
    #[test]
    fn serial_exhaustion_preserves_live_receipts_and_denials() {
        let mut l = CompletionLedger::new(7, 2).unwrap();
        // Isolated fresh ledger; skip unused serials, never rewind.
        l.next_serial = u64::MAX - 2;
        let a = l.register(1).unwrap();
        assert!(l.register(1).is_err());
        let b = l.register(2).unwrap();
        assert_eq!(a.serial, u64::MAX - 2);
        assert_eq!(b.serial, u64::MAX - 1);
        assert!(Arc::ptr_eq(&a.identity, &b.identity));
        l.complete(&a).unwrap();
        for _ in 0..1024 {
            assert!(l.register(1).is_err());
            assert_eq!(l.next_serial, u64::MAX);
            assert!(l.complete(&a).is_err());
            assert_eq!(l.pending.len(), 1);
        }
        l.complete(&b).unwrap();
        assert!(l.is_empty());
        assert!(l.register(1).is_err());
    }

    // Independent token-index oracle: two live ledgers of equal generation,
    // two reusable operations, retained stale tokens, and a foreign receipt.
    // Exhaust every length-five history; no production change or I/O oracle.
    #[test]
    fn bounded_receipt_histories_refine_independent_oracle() {
        const ACTIONS: usize = 14;
        const DEPTH: u32 = 5;
        let mut transitions = 0usize;
        let mut accepts = 0usize;
        let mut denies = 0usize;
        for mut word in 0..ACTIONS.pow(DEPTH) {
            let mut ledgers = [CompletionLedger::new(7, 1).unwrap(), CompletionLedger::new(7, 1).unwrap()];
            let mut expected: [[Option<usize>; 2]; 2] = [[None; 2]; 2];
            let mut receipts = Vec::new();
            let mut origins = Vec::new();
            for _ in 0..DEPTH {
                let action = word % ACTIONS;
                word /= ACTIONS;
                let owner = action % 2;
                if action < 4 {
                    let operation = action / 2;
                    let want = expected[owner].iter().all(Option::is_none);
                    let got = ledgers[owner].register((operation + 1) as u64);
                    assert_eq!(got.is_ok(), want);
                    if let Ok(receipt) = got {
                        expected[owner][operation] = Some(receipts.len());
                        origins.push((owner, operation));
                        receipts.push(receipt);
                    }
                    if want { accepts += 1; } else { denies += 1; }
                } else {
                    let token = (action - 4) / 2;
                    // Unissued tokens are not constructible in the public API.
                    // Use an authentic foreign-generation receipt instead.
                    let foreign = CompletionLedger::new(8, 1).unwrap().register(1).unwrap();
                    let receipt = receipts.get(token).unwrap_or(&foreign);
                    let want = origins.get(token).is_some_and(|&(o, op)|
                        o == owner && expected[o][op] == Some(token));
                    assert_eq!(ledgers[owner].complete(receipt).is_ok(), want);
                    if want {
                        let (o, op) = origins[token];
                        expected[o][op] = None;
                        accepts += 1;
                    } else { denies += 1; }
                }
                for o in 0..2 {
                    assert_eq!(ledgers[o].is_empty(), expected[o].iter().all(Option::is_none));
                    assert_eq!(ledgers[o].pending.len(), expected[o].iter().filter(|v| v.is_some()).count());
                    for op in 0..2 {
                        assert_eq!(ledgers[o].pending.contains_key(&((op + 1) as u64)), expected[o][op].is_some());
                    }
                }
                transitions += 1;
            }
        }
        assert_eq!(transitions, ACTIONS.pow(DEPTH) * DEPTH as usize);
        assert_eq!(accepts + denies, transitions);
        assert!(accepts > 0 && denies > 0);
        println!("RECEIPT_LEDGER_REFINEMENT_PASS histories={} transitions={} accepted={} denied={}", ACTIONS.pow(DEPTH), transitions, accepts, denies);
    }

}
