//! Independent bounded host reference; not compiler-generated guest or runtime parity.
use std::io::{self, Write};
const PARENT: [usize; 6] = [0, 0, 0, 1, 2, 4];
const CAP: [[u64; 2]; 6] = [[3,3],[2,2],[3,3],[2,2],[2,3],[3,3]];
const Q: [[u64; 2]; 2] = [[2,1],[1,2]];
const NODES: [usize; 3] = [0,3,5];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Handle { owner: usize, generation: u64 }
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Slot { node: Option<usize>, generation: u64 }
#[derive(Clone, Default)]
struct Ledger { slots: [Slot; 2] }
impl Ledger {
    fn charges(&self) -> [[u64;2];6] {
        let mut used = [[0u64;2];6];
        for (owner, slot) in self.slots.iter().enumerate() {
            if let Some(mut n) = slot.node {
                loop {
                    for p in 0..2 { used[n][p] = used[n][p].checked_add(Q[owner][p]).unwrap(); }
                    if n == 0 { break; }
                    n = PARENT[n];
                }
            }
        }
        used
    }
    fn fits(&self) -> bool {
        self.charges().iter().zip(CAP.iter()).all(|(a,b)| a.iter().zip(b).all(|(x,y)| x <= y))
    }
    fn replace(&mut self, owner: usize, node: Option<usize>) -> Option<Handle> {
        let generation = self.slots[owner].generation.checked_add(1)?;
        // Reserve the last representable generation for retirement.
        if node.is_some() && generation == u64::MAX { return None; }
        let mut candidate = self.clone();
        candidate.slots[owner] = Slot { node, generation };
        if !candidate.fits() { return None; }
        *self = candidate;
        Some(Handle { owner, generation })
    }
    fn reserve(&mut self, owner: usize, node: usize) -> Option<Handle> {
        if self.slots[owner].node.is_some() { return None; }
        self.replace(owner, Some(node))
    }
    fn valid(&self, h: Handle) -> bool {
        let slot = self.slots[h.owner];
        slot.node.is_some() && slot.generation == h.generation
    }
    fn transfer(&mut self, h: Handle, node: usize) -> Option<Handle> {
        if !self.valid(h) || self.slots[h.owner].node == Some(node) { return None; }
        self.replace(h.owner, Some(node))
    }
    fn retire(&mut self, h: Handle) -> bool {
        self.valid(h) && self.replace(h.owner, None).is_some()
    }
}
// Terminal generation is reserved for retirement, not occupancy.
fn check_generation_boundary() {
    let mut l = Ledger::default();
    l.slots[0].generation = u64::MAX - 1;
    let before = l.slots;
    assert!(l.reserve(0, 0).is_none());
    assert_eq!(l.slots, before);
    l.slots[0].generation = u64::MAX - 2;
    let h = l.reserve(0, 0).unwrap();
    assert_eq!(h.generation, u64::MAX - 1);
    let before = l.slots;
    assert!(l.transfer(h, 3).is_none());
    assert_eq!(l.slots, before);
    assert!(l.retire(h));
    assert_eq!(l.slots[0], Slot { node: None, generation: u64::MAX });
    assert_eq!(l.charges(), [[0;2];6]);
    let before = l.slots;
    assert!(!l.retire(h));
    assert!(l.transfer(h, 3).is_none());
    assert!(l.reserve(0, 0).is_none());
    assert_eq!(l.slots, before);
    let other = l.reserve(1, 5).unwrap();
    assert!(l.retire(other));
    assert_eq!(l.slots[0], before[0]);
    assert_eq!(l.charges(), [[0;2];6]);
}
fn main() -> io::Result<()> {
    check_generation_boundary();
    let full = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--full-state") => true,
        _ => panic!("unknown trace mode"),
    };
    let mut stale_attempts = 0usize;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let (mut accepted, mut denied) = (0usize,0usize);
    const RADIX: usize = 18;
    const HISTORIES: usize = RADIX.pow(4);
    for h in 0..HISTORIES {
        let mut ledger = Ledger::default();
        let mut live = [None;2]; let mut old = [None;2];
        let mut code = h;
        write!(out,"{h}")?;
        for _ in 0..4 {
            let action = code % RADIX; code /= RADIX;
            let (owner, op) = (action % 2, action / 2);
            let before = ledger.charges();
            let old_slots = ledger.slots;
            let old_live = live;
            let old_handles = old;
            if op >= 7 && old[owner].is_some() { stale_attempts += 1; }
            let ok = match op {
                0..=2 if live[owner].is_none() => {
                    let r = ledger.reserve(owner,NODES[op]); live[owner] = r; r.is_some()
                }
                3..=5 if live[owner].is_some() => {
                    let r = ledger.transfer(live[owner].unwrap(),NODES[op-3]);
                    if r.is_some() { old[owner]=live[owner]; live[owner]=r; }
                    r.is_some()
                }
                6 if live[owner].is_some() => {
                    assert!(ledger.retire(live[owner].unwrap()));
                    old[owner]=live[owner];live[owner]=None;true
                }
                7 if old[owner].is_some() => { assert!(!ledger.retire(old[owner].unwrap()));false }
                8 if old[owner].is_some() => { assert!(ledger.transfer(old[owner].unwrap(),5).is_none());false }
                _ => false
            };
            let after = ledger.charges();
            if ok { accepted+=1; } else {
                denied+=1;
                assert_eq!(before,after);
                assert_eq!(old_slots,ledger.slots);
                assert_eq!(old_live,live);
                assert_eq!(old_handles,old);
            }
            for o in 0..2 {
                match live[o] {
                    Some(handle) => assert!(handle.owner==o && ledger.valid(handle)),
                    None => assert!(ledger.slots[o].node.is_none()),
                }
                if let Some(handle) = old[o] {
                    assert!(handle.owner==o && !ledger.valid(handle));
                }
            }
            write!(out,"\t{}",u8::from(ok))?;
            for v in after { write!(out,",{},{}",v[0],v[1])?; }
            if full {
                for o in 0..2 {
                    let slot = ledger.slots[o];
                    let node = slot.node.map_or(-1i128, |n| n as i128);
                    let live_gen = live[o].map_or(-1i128, |h| i128::from(h.generation));
                    let old_gen = old[o].map_or(-1i128, |h| i128::from(h.generation));
                    write!(out,",{},{},{},{}",node,slot.generation,live_gen,old_gen)?;
                }
            }
        }
        writeln!(out)?;
        for handle in live.into_iter().flatten() { assert!(ledger.retire(handle)); }
        assert_eq!(ledger.charges(),[[0;2];6]);
    }
    out.flush()?;
    assert_eq!((accepted,denied),(133524,286380));
    assert_eq!(stale_attempts,2320);
    eprintln!("CBC_TREE_PARITY_PASS histories={HISTORIES} operations={} accepted={accepted} denied={denied}",HISTORIES*4);
    Ok(())
}
