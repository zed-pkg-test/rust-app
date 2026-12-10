//! Trusted host logical escrow ledger, not a mailbox transport or physical allocator.
//! Caller authentication and physical release receipts belong to the scheduler.
//! No payload pointers, guest constructors, or cross-process serialization.
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorEpoch { pub id: u64, pub incarnation: u64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase { Owned, Escrow, Retiring }
#[derive(Clone, Debug)]
pub struct Receipt { issuer: Arc<()>, generation: u64, owner: ActorEpoch, phase: Phase }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { InvalidActor, Closed, Busy, Stale, Exhausted, Capacity }
pub struct EscrowLedger {
    issuer: Arc<()>, actors: [ActorEpoch; 2], open: [bool; 2],
    generation: u64, slot: Option<(usize, Phase, usize)>, caps: [usize; 2],
}
impl EscrowLedger {
    pub fn new(actors: [ActorEpoch; 2], caps: [usize; 2]) -> Result<Self, Error> {
        if actors.iter().any(|a| a.id == 0 || a.incarnation == 0) || actors[0].id == actors[1].id {
            return Err(Error::InvalidActor);
        }
        Ok(Self { issuer: Arc::new(()), actors, open: [true; 2], generation: 0, slot: None, caps })
    }
    fn actor(&self, a: ActorEpoch) -> Result<usize, Error> {
        self.actors.iter().position(|x| *x == a).ok_or(Error::InvalidActor)
    }
    fn receipt(&self) -> Receipt {
        let (i,p,_) = self.slot.expect("occupied");
        Receipt { issuer: self.issuer.clone(), generation: self.generation, owner: self.actors[i], phase: p }
    }
    fn validate(&self, r: &Receipt, phase: Phase) -> Result<(usize, usize), Error> {
        let (i,p,n) = self.slot.ok_or(Error::Stale)?;
        if !Arc::ptr_eq(&self.issuer,&r.issuer) || r.generation != self.generation ||
            r.owner != self.actors[i] || r.phase != phase || p != phase { return Err(Error::Stale); }
        Ok((i,n))
    }
    pub fn charges(&self) -> [usize; 2] {
        let mut c = [0;2]; if let Some((i,_,n)) = self.slot { c[i] = n; } c
    }
    pub fn admit(&mut self, caller: ActorEpoch, bytes: usize) -> Result<Receipt, Error> {
        let i = self.actor(caller)?;
        if !self.open[i] { return Err(Error::Closed); }
        if self.slot.is_some() { return Err(Error::Busy); }
        if bytes == 0 || bytes > self.caps[i] { return Err(Error::Capacity); }
        self.generation = self.generation.checked_add(1).ok_or(Error::Exhausted)?;
        self.slot = Some((i,Phase::Owned,bytes)); Ok(self.receipt())
    }
    pub fn send(&mut self, caller: ActorEpoch, r: &Receipt) -> Result<Receipt, Error> {
        let (i,n) = self.validate(r,Phase::Owned)?;
        if self.actor(caller)? != i { return Err(Error::InvalidActor); }
        if !self.open[i] || !self.open[1-i] { return Err(Error::Closed); }
        self.generation = self.generation.checked_add(1).ok_or(Error::Exhausted)?;
        self.slot = Some((i,Phase::Escrow,n)); Ok(self.receipt())
    }
    pub fn receive(&mut self, caller: ActorEpoch, r: &Receipt) -> Result<Receipt, Error> {
        let (i,n) = self.validate(r,Phase::Escrow)?;
        if self.actor(caller)? != 1-i { return Err(Error::InvalidActor); }
        if !self.open[1-i] { return Err(Error::Closed); }
        if n > self.caps[1-i] { return Err(Error::Capacity); }
        self.slot = Some((1-i,Phase::Owned,n)); Ok(self.receipt())
    }
    pub fn cancel(&mut self, caller: ActorEpoch, r: &Receipt) -> Result<Receipt, Error> {
        let (i,n) = self.validate(r,Phase::Escrow)?;
        if self.actor(caller)? != i { return Err(Error::InvalidActor); }
        self.slot = Some((i,Phase::Owned,n)); Ok(self.receipt())
    }
    /// Trusted scheduler: returns newly issued ownership or retirement authority
    /// only when STOP changes the slot phase. No physical quiescence implied.
    pub fn stop(&mut self, caller: ActorEpoch) -> Result<Option<Receipt>, Error> {
        let a = self.actor(caller)?;
        self.open[a] = false;
        if let Some((i,p,n)) = self.slot {
            if p == Phase::Escrow || (p == Phase::Owned && i == a) {
                self.slot = Some((i,if self.open[i] { Phase::Owned } else { Phase::Retiring },n));
                return Ok(Some(self.receipt()));
            }
        }
        Ok(None)
    }
    /// Trusted host only: caller must independently establish physical release
    /// of this exact allocation before debiting the logical charge.
    pub fn confirm_released(&mut self, caller: ActorEpoch, r: &Receipt) -> Result<(), Error> {
        if r.phase == Phase::Escrow { return Err(Error::Stale); }
        let (i,_) = self.validate(r,r.phase)?;
        if self.actor(caller)? != i { return Err(Error::InvalidActor); }
        self.slot = None; Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn actors(epoch:u64)->[ActorEpoch;2] { [ActorEpoch{id:1,incarnation:epoch},ActorEpoch{id:2,incarnation:epoch}] }
    #[test]
    fn escrow_receipt_domain_restart_and_phase_fencing() {
        for epoch in 1..=64 {
            let [a,b]=actors(epoch);
            let mut l=EscrowLedger::new([a,b],[32,16]).unwrap();
            let mut other=EscrowLedger::new([a,b],[32,16]).unwrap();
            let old=l.admit(a,32).unwrap(); let foreign=other.admit(a,32).unwrap();
            assert!(matches!(l.send(a,&foreign),Err(Error::Stale)));
            let ticket=l.send(a,&old).unwrap();
            assert!(matches!(l.receive(b,&ticket),Err(Error::Capacity)));
            assert_eq!(l.charges(),[32,0]);
            let back=l.cancel(a,&ticket).unwrap();
            assert!(matches!(l.confirm_released(a,&ticket),Err(Error::Stale)));
            assert!(matches!(l.send(a,&old),Err(Error::Stale)));
            assert!(matches!(l.send(actors(epoch+1)[0],&back),Err(Error::InvalidActor)));
            let t=l.send(a,&back).unwrap();
            let returned=l.stop(b).unwrap().unwrap();
            assert!(matches!(l.receive(b,&t),Err(Error::Stale)));
            let retiring=l.stop(a).unwrap().unwrap();
            assert!(matches!(l.confirm_released(a,&returned),Err(Error::Stale)));
            l.confirm_released(a,&retiring).unwrap();
            assert_eq!(l.charges(),[0,0]);
            assert!(matches!(l.confirm_released(a,&retiring),Err(Error::Stale)));
            let mut restarted=EscrowLedger::new(actors(epoch+1),[32,32]).unwrap();
            let fresh=restarted.admit(actors(epoch+1)[0],32).unwrap();
            assert!(matches!(restarted.confirm_released(actors(epoch+1)[0],&old),Err(Error::Stale)));
            restarted.confirm_released(actors(epoch+1)[0],&fresh).unwrap();
        }
    }
    #[test]
    fn escrow_generation_exhaustion_allows_reclamation() {
        let [a,b]=actors(1);
        let mut l=EscrowLedger::new([a,b],[32,32]).unwrap();
        l.generation=u64::MAX-1;
        let r=l.admit(a,1).unwrap();
        assert!(matches!(l.send(a,&r),Err(Error::Exhausted)));
        l.confirm_released(a,&r).unwrap();
        assert!(matches!(l.admit(a,1),Err(Error::Exhausted)));
    }
}
