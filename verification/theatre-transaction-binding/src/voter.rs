//! Fixed-roster host voter reference shared with Rust backend; not Cranelift lowering.
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub type Id = [u8;16];
pub type Value = [u8;32];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prior { pub ballot:u64, pub value:Value }
#[derive(Clone, Copy, Debug)]
pub struct PrepareVote {
    pub signer:Id, pub ballot:u64, pub prior:Option<Prior>, pub signature:[u8;64],
}
#[derive(Clone, Copy, Debug)]
pub struct AcceptVote {
    pub signer:Id, pub ballot:u64, pub value:Value, pub signature:[u8;64],
}
#[derive(Debug, PartialEq, Eq)]
pub enum Reject { Roster, Scope, Count, Signer, Duplicate, Signature, Prior, Conflict }

pub struct Roster {
    domain:Id, digest:Value, members:BTreeMap<Id,VerifyingKey>,
}
impl Roster {
    /// Configuration must come from trusted enrollment, not a peer message.
    pub fn new(domain:Id, entries:&[(Id,[u8;32])]) -> Result<Self,Reject> {
        if domain==[0;16] || !(3..=31).contains(&entries.len()) { return Err(Reject::Roster); }
        let mut members=BTreeMap::new();let mut keys=BTreeSet::new();
        for (id,bytes) in entries {
            let key=VerifyingKey::from_bytes(bytes).map_err(|_| Reject::Roster)?;
            if *id==[0;16] || key.is_weak() || !keys.insert(*bytes) || members.insert(*id,key).is_some() {
                return Err(Reject::Roster);
            }
        }
        let mut hash=Sha256::new();
        hash.update(b"atto-reference-roster-v1");hash.update(domain);
        hash.update([members.len() as u8]);
        for (id,key) in &members { hash.update(id);hash.update(key.as_bytes()); }
        Ok(Self{domain,digest:hash.finalize().into(),members})
    }
    pub fn digest(&self)->Value {self.digest}
    fn prefix(&self, kind:u8, signer:Id, ballot:u64)->Vec<u8>{
        let mut out=b"atto-reference-vote-v1".to_vec();
        out.push(kind);out.extend(self.domain);out.extend(self.digest);
        out.extend(signer);out.extend(ballot.to_be_bytes());out
    }
    /// Sign only after the corresponding acceptor state is durably committed.
    pub fn prepare_message(&self, signer:Id, ballot:u64, prior:Option<Prior>)->Vec<u8>{
        let mut out=self.prefix(1,signer,ballot);
        match prior {None=>out.push(0),Some(p)=>{out.push(1);out.extend(p.ballot.to_be_bytes());out.extend(p.value);}}
        out
    }
    /// Phase tags separate prepare evidence from actual acceptance.
    pub fn accept_message(&self, signer:Id, ballot:u64, value:Value)->Vec<u8>{
        let mut out=self.prefix(2,signer,ballot);out.extend(value);out
    }
    fn count(&self,n:usize,ballot:u64)->Result<(),Reject>{
        if ballot==0{return Err(Reject::Scope)}
        if n<=self.members.len()/2||n>self.members.len(){return Err(Reject::Count)}
        Ok(())
    }
    fn verify(&self,seen:&mut BTreeSet<Id>,id:Id,msg:&[u8],sig:&[u8;64])->Result<(),Reject>{
        let key=self.members.get(&id).ok_or(Reject::Signer)?;
        if !seen.insert(id){return Err(Reject::Duplicate)}
        key.verify_strict(msg,&Signature::from_bytes(sig)).map_err(|_|Reject::Signature)
    }
    pub fn select(&self,ballot:u64,votes:&[PrepareVote],fallback:Value)->Result<Value,Reject>{
        self.count(votes.len(),ballot)?;
        let mut seen=BTreeSet::new();let mut accepted=BTreeMap::new();
        for v in votes {
            if v.ballot!=ballot{return Err(Reject::Scope)}
            self.verify(&mut seen,v.signer,&self.prepare_message(v.signer,v.ballot,v.prior),&v.signature)?;
            if let Some(p)=v.prior {
                if p.ballot==0||p.ballot>ballot{return Err(Reject::Prior)}
                if let Some(old)=accepted.insert(p.ballot,p.value){
                    if old!=p.value{return Err(Reject::Conflict)}
                }
            }
        }
        Ok(accepted.last_key_value().map_or(fallback,|(_,v)|*v))
    }
    pub fn certify(&self,ballot:u64,value:Value,votes:&[AcceptVote])->Result<Certificate,Reject>{
        self.count(votes.len(),ballot)?;
        let mut seen=BTreeSet::new();
        for v in votes{
            if v.ballot!=ballot||v.value!=value{return Err(Reject::Scope)}
            self.verify(&mut seen,v.signer,&self.accept_message(v.signer,v.ballot,v.value),&v.signature)?;
        }
        Ok(Certificate{domain:self.domain,roster:self.digest,ballot,value})
    }
}
/// Historical agreement evidence, not a current leadership lease or mutation permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Certificate{domain:Id,roster:Value,ballot:u64,value:Value}
impl Certificate{
    pub fn domain(&self)->Id{self.domain}
    pub fn roster(&self)->Value{self.roster}
    pub fn ballot(&self)->u64{self.ballot}
    pub fn value(&self)->Value{self.value}
}

mod durable_acceptor;
