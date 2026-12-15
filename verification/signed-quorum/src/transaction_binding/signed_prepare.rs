//! Local host reference: trusted per-incarnation enrollment, durable prepare before signature.
//! This is not a remote transport, production authority service, or Raft implementation.
use super::{Participant, Plan, Prepared};
use crate::{Id, Value};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{collections::{BTreeMap,BTreeSet},path::Path,time::Duration};
type R<T> = Result<T,Box<dyn std::error::Error+Send+Sync>>;

#[derive(Clone,Copy,Debug)]
pub struct SignedPrepare { pub evidence:Prepared, pub signature:[u8;64] }
fn message(e:&Prepared)->Vec<u8>{
    let mut b=b"atto-tx-prepare-receipt-v1\0".to_vec();
    b.extend(e.plan_digest);b.extend(e.participant.id);
    b.extend(e.participant.epoch.to_be_bytes());b.extend(e.participant.intent);b
}
/// Enrollment is a trusted immutable snapshot for the transaction; callers must
/// not substitute the current incarnation's key for a historical prepared key.
pub struct Enrollment(BTreeMap<(Id,u64),VerifyingKey>);
impl Enrollment {
    pub fn new(entries:&[(Id,u64,[u8;32])])->R<Self>{
        if !(1..=32).contains(&entries.len()){return Err("enrollment count".into())}
        let mut map=BTreeMap::new();let mut ids=BTreeSet::new();let mut keys=BTreeSet::new();
        for (id,epoch,bytes) in entries{
            let k=VerifyingKey::from_bytes(bytes)?;
            if *id==[0;16]||*epoch==0||k.is_weak()||!ids.insert(*id)||!keys.insert(*bytes){
                return Err("invalid enrollment".into())
            }
            map.insert((*id,*epoch),k);
        }
        Ok(Self(map))
    }
    pub fn verify(&self,plan:&Plan,receipts:&[SignedPrepare])->R<Vec<Prepared>>{
        if receipts.len()!=plan.participants.len()||self.0.len()!=plan.participants.len(){return Err("incomplete evidence".into())}
        let evidence:Vec<_>=receipts.iter().map(|r|r.evidence).collect();
        plan.check_prepares(&evidence).map_err(|e|format!("{e:?}"))?;
        for r in receipts{
            let p=r.evidence.participant;
            let key=self.0.get(&(p.id,p.epoch)).ok_or("unknown incarnation")?;
            key.verify_strict(&message(&r.evidence),&Signature::from_bytes(&r.signature))?;
        }
        Ok(evidence)
    }
}
/// Trusted local participant store, one enrolled incarnation. Never recreates a
/// missing store during recovery. It retains all prepared records indefinitely.
pub struct PrepareStore { db:Connection,id:Id,epoch:u64,key:SigningKey }
impl PrepareStore {
    fn connect(path:&Path,id:Id,epoch:u64,key:SigningKey)->R<Self>{
        if id==[0;16]||epoch==0{return Err("invalid identity".into())}
        let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::from_secs(5))?;
        let mode:String=db.query_row("PRAGMA journal_mode=WAL",[],|r|r.get(0))?;
        if mode!="wal"{return Err("WAL unavailable".into())}
        db.pragma_update(None,"synchronous","FULL")?;
        let sync:i64=db.pragma_query_value(None,"synchronous",|r|r.get(0))?;
        if sync!=2{return Err("FULL unavailable".into())}
        Ok(Self{db,id,epoch,key})
    }
    pub fn provision(path:&Path,id:Id,epoch:u64,key:SigningKey)->R<Self>{
        if id==[0;16]||epoch==0{return Err("invalid identity".into())}
        let mut opts=std::fs::OpenOptions::new();opts.create_new(true).write(true);
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
        opts.open(path)?;
        let mut s=Self::connect(path,id,epoch,key)?;
        let tx=s.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("CREATE TABLE owner(slot INTEGER PRIMARY KEY CHECK(slot=1),id BLOB NOT NULL CHECK(length(id)=16),epoch BLOB NOT NULL CHECK(length(epoch)=8),key BLOB NOT NULL CHECK(length(key)=32)) STRICT;
          CREATE TABLE prepared(domain BLOB PRIMARY KEY CHECK(length(domain)=16),plan BLOB NOT NULL CHECK(length(plan)=32),intent BLOB NOT NULL CHECK(length(intent)=32)) STRICT;")?;
        tx.execute("INSERT INTO owner VALUES(1,?1,?2,?3)",params![&id[..],&epoch.to_be_bytes()[..],&s.key.verifying_key().to_bytes()[..]])?;
        tx.commit()?;Ok(s)
    }
    fn check_owner(db:&Connection,id:Id,epoch:u64,key:[u8;32])->R<()>{
        let (a,b,c):(Vec<u8>,Vec<u8>,Vec<u8>)=db.query_row("SELECT CASE WHEN typeof(id)='blob' AND length(id)=16 THEN id END, CASE WHEN typeof(epoch)='blob' AND length(epoch)=8 THEN epoch END, CASE WHEN typeof(key)='blob' AND length(key)=32 THEN key END FROM owner WHERE slot=1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        if a.as_slice()!=id||b.as_slice()!=epoch.to_be_bytes()||c.as_slice()!=key{return Err("owner mismatch".into())}
        Ok(())
    }
    pub fn open(path:&Path,id:Id,epoch:u64,key:SigningKey)->R<Self>{
        let s=Self::connect(path,id,epoch,key)?;
        Self::check_owner(&s.db,id,epoch,s.key.verifying_key().to_bytes())?;Ok(s)
    }
    pub fn prepare(&mut self,plan:&Plan)->R<SignedPrepare>{
        let p=*plan.participants.iter().find(|p|p.id==self.id&&p.epoch==self.epoch).ok_or("not enrolled participant")?;
        let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::check_owner(&tx,self.id,self.epoch,self.key.verifying_key().to_bytes())?;
        let read=|db:&Connection| -> R<Option<(Vec<u8>,Vec<u8>)>> {Ok(db.query_row("SELECT CASE WHEN typeof(plan)='blob' AND length(plan)=32 THEN plan END, CASE WHEN typeof(intent)='blob' AND length(intent)=32 THEN intent END FROM prepared WHERE domain=?1",[&plan.domain[..]],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)};
        let prior=read(&tx)?;
        match prior{
            Some((h,i)) if h.as_slice()==plan.digest()&&i.as_slice()==p.intent=>{},
            Some(_)=>return Err("decision domain reused".into()),
            None=>{if tx.execute("INSERT INTO prepared VALUES(?1,?2,?3)",params![&plan.domain[..],&plan.digest()[..],&p.intent[..]])?!=1{return Err("preparation not persisted".into())}}
        }
        Self::check_owner(&tx,self.id,self.epoch,self.key.verifying_key().to_bytes())?;
        if !read(&tx)?.is_some_and(|(h,i)|h.as_slice()==plan.digest()&&i.as_slice()==p.intent){return Err("preparation readback mismatch".into())}
        // A failed durable commit cannot return a signed receipt.
        tx.commit()?;
        let evidence=Prepared{plan_digest:plan.digest(),participant:p};
        Ok(SignedPrepare{evidence,signature:self.key.sign(&message(&evidence)).to_bytes()})
    }
}

/// Host-only transaction-facing journal. Owns the generic journal; a bound
/// database cannot be opened by the generic API. Trusted enrollment is fixed.
/// No live consensus, external anti-rollback anchor, or resource mutation authority.
pub struct TransactionJournal {
    journal: crate::decision_journal::Journal,
    plan: Plan,
    enrollment: Enrollment,
}
impl TransactionJournal {
    fn scope(plan:&Plan,enrollment:&Enrollment,roster:&crate::Roster)->R<Value>{
        use sha2::{Digest,Sha256};
        if roster.domain!=plan.domain || enrollment.0.len()!=plan.participants.len(){
            return Err("transaction enrollment mismatch".into())
        }
        let mut h=Sha256::new();h.update(b"atto-tx-journal-scope-v1\0");h.update(plan.digest());
        for p in &plan.participants{
            let k=enrollment.0.get(&(p.id,p.epoch)).ok_or("missing enrolled incarnation")?;
            h.update(p.id);h.update(p.epoch.to_be_bytes());h.update(k.as_bytes());
        }
        Ok(h.finalize().into())
    }
    pub fn provision(path:&Path,roster:crate::Roster,plan:Plan,enrollment:Enrollment)->R<Self>{
        let scope=Self::scope(&plan,&enrollment,&roster)?;
        let journal=crate::decision_journal::Journal::provision_bound(path,roster,scope)?;
        Ok(Self{journal,plan,enrollment})
    }
    pub fn open(path:&Path,roster:crate::Roster,plan:Plan,enrollment:Enrollment)->R<Self>{
        let scope=Self::scope(&plan,&enrollment,&roster)?;
        let journal=crate::decision_journal::Journal::open_bound(path,roster,scope)?;
        let mut s=Self{journal,plan,enrollment};s.recover()?;Ok(s)
    }
    fn encode(receipts:&[SignedPrepare])->Vec<u8>{
        let mut sorted=receipts.to_vec();sorted.sort_by_key(|r|r.evidence.participant.id);
        let mut out=Vec::with_capacity(1+152*sorted.len());out.push(sorted.len() as u8);
        for r in sorted{
            let e=r.evidence;out.extend(e.plan_digest);out.extend(e.participant.id);
            out.extend(e.participant.epoch.to_be_bytes());out.extend(e.participant.intent);
            out.extend(r.signature);
        }
        out
    }
    fn decode(bytes:&[u8])->R<Vec<SignedPrepare>>{
        if bytes.is_empty()||bytes[0]>32||bytes.len()!=1+152*usize::from(bytes[0]){
            return Err("invalid receipt encoding".into())
        }
        let mut out=Vec::<SignedPrepare>::new();
        for row in bytes[1..].chunks_exact(152){
            let participant=Participant{id:row[32..48].try_into()?,epoch:u64::from_be_bytes(row[48..56].try_into()?),intent:row[56..88].try_into()?};
            if out.last().is_some_and(|r|r.evidence.participant.id>=participant.id){return Err("noncanonical receipt order".into())}
            out.push(SignedPrepare{evidence:Prepared{plan_digest:row[..32].try_into()?,participant},signature:row[88..].try_into()?});
        }
        Ok(out)
    }
    fn check(&self,decision:super::Decision,receipts:&[SignedPrepare])->R<()>{
        match decision{
            super::Decision::Commit=>{self.enrollment.verify(&self.plan,receipts)?;},
            super::Decision::Abort=>if !receipts.is_empty(){return Err("abort must not carry prepare receipts".into())},
        }
        Ok(())
    }
    pub fn publish(&mut self,ballot:u64,decision:super::Decision,receipts:&[SignedPrepare],votes:&[crate::AcceptVote])->R<crate::decision_journal::Publication>{
        self.check(decision,receipts)?;
        // Also reauthenticate any prior decision before reporting replay/conflict.
        self.recover()?;
        self.journal.publish_bound(ballot,self.plan.decision_value(decision),votes,&Self::encode(receipts))
    }
    pub fn recover(&mut self)->R<Option<super::Decision>>{
        let Some((cert,bytes))=self.journal.recover_bound()? else{return Ok(None)};
        let decision=if cert.value()==self.plan.decision_value(super::Decision::Commit){super::Decision::Commit}
            else if cert.value()==self.plan.decision_value(super::Decision::Abort){super::Decision::Abort}
            else{return Err("foreign transaction decision".into())};
        self.check(decision,&Self::decode(&bytes)?)?;
        Ok(Some(decision))
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{AcceptVote,Roster,decision_journal::{Journal,Publication},transaction_binding::Decision};
    fn parts()->Vec<Participant>{(1..=3).map(|i|Participant{id:[i;16],epoch:match i{1=>1,2=>9007199254740993,_=>u64::MAX},intent:[i+10;32]}).collect()}
    fn key(i:u8)->SigningKey{SigningKey::from_bytes(&[i;32])}
    fn plan(tx:u8)->Plan{Plan::new([1;16],[2;16],[tx;16],parts()).unwrap()}
    fn enrollment()->Enrollment{Enrollment::new(&parts().iter().map(|p|(p.id,p.epoch,key(p.id[0]).verifying_key().to_bytes())).collect::<Vec<_>>()).unwrap()}
    fn hex(bytes:&[u8])->String{bytes.iter().map(|x|format!("{x:02x}")).collect()}
    #[test]
    fn durable_issuance_and_signed_decision(){
        let tmp=tempfile::tempdir().unwrap();let p=plan(3);let foreign=plan(4);let mut receipts=vec![];
        let gold=["7753074777750a67751bd2d8a70e20a3bf19a2ea2f8147e10387ffadc89952e1f7cdca373142445573a883b0e5093b15f583dbeb5899bfbf19383d5fc3d9fc05","21d98602258ccc8f3c9b3ce16767d4f36bdf3473d5b233c69c4982b81cf44d5ad6df7adefdd48b87eea90ca9ea6daaccf280875d8e551d8eba84c52c60f8810d","a94184fcb3cda40355d35d8aab1c8f1d0b4d3a7afe2e460fcd7f2abbbb3c68ed52fbe8cc352d0258bd28746201651f68a987a1d9e3a60c0acac9dd306bf98e04"];
        for (i,part) in parts().iter().enumerate(){
            let path=tmp.path().join(format!("p{i}"));
            assert!(PrepareStore::open(&path,part.id,part.epoch,key(part.id[0])).is_err());
            let mut s=PrepareStore::provision(&path,part.id,part.epoch,key(part.id[0])).unwrap();
            s.db.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON prepared BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
            assert!(s.prepare(&p).is_err());
            assert_eq!(s.db.query_row("SELECT count(*) FROM prepared",[],|r|r.get::<_,i64>(0)).unwrap(),0);
            s.db.execute_batch("DROP TRIGGER fail;").unwrap();
            let r=s.prepare(&p).unwrap();assert_eq!(hex(&r.signature),gold[i]);drop(s);
            assert!(PrepareStore::open(&path,part.id,part.epoch,key(9)).is_err());
            assert!(PrepareStore::open(&path,part.id,part.epoch.wrapping_add(1),key(part.id[0])).is_err());
            let mut s=PrepareStore::open(&path,part.id,part.epoch,key(part.id[0])).unwrap();
            assert_eq!(s.prepare(&p).unwrap().signature,r.signature);
            assert!(s.prepare(&foreign).is_err());receipts.push(r);
        }
        let enrolled=enrollment();
        for mask in 0..8 {let rs:Vec<_>=receipts.iter().enumerate().filter(|(i,_)|mask&(1<<i)!=0).map(|(_,r)|*r).collect();assert_eq!(enrolled.verify(&p,&rs).is_ok(),mask==7);}
        for bit in 0..512 {let mut bad=receipts.clone();bad[1].signature[bit/8]^=1<<(bit%8);assert!(enrolled.verify(&p,&bad).is_err());}
        let mut bad=receipts.clone();for r in &mut bad{r.evidence.plan_digest=foreign.digest();}assert!(enrolled.verify(&foreign,&bad).is_err());
        let evidence=enrolled.verify(&p,&receipts).unwrap();
        let entries:Vec<_>=(1..=5).map(|i|([i;16],key(i+10).verifying_key().to_bytes())).collect();
        let roster=Roster::new([1;16],&entries).unwrap();let v=p.decision_value(Decision::Commit);
        let votes:Vec<_>=(1..=3).map(|i|{let signer=[i;16];AcceptVote{signer,ballot:1,value:v,signature:key(i+10).sign(&roster.accept_message(signer,1,v)).to_bytes()}}).collect();
        assert!(p.certify(&roster,1,Decision::Commit,&evidence,&votes).is_ok());
        let path=tmp.path().join("decision");let mut j=Journal::provision(&path,roster).unwrap();
        assert!(matches!(j.publish(1,v,&votes).unwrap(),Publication::New(_)));drop(j);
        let mut j=Journal::open(&path,Roster::new([1;16],&entries).unwrap()).unwrap();
        assert_eq!(j.recover().unwrap().unwrap().value(),v);
        println!("DURABLE_SIGNED_PREPARE_PASS goldens=3 rollback=3 subsets=8 bitflips=512 guest_atto=0");
    }
    #[test]
    fn enrollment_rejects_aliases(){
        let p=parts();let a=key(1).verifying_key().to_bytes();let b=key(2).verifying_key().to_bytes();
        assert!(Enrollment::new(&[(p[0].id,p[0].epoch,a),(p[1].id,p[1].epoch,a)]).is_err());
        assert!(Enrollment::new(&[(p[0].id,1,a),(p[0].id,2,b)]).is_err());
        assert!(Enrollment::new(&[(p[0].id,0,a)]).is_err());
    }

    #[test]
    fn bound_journal_persists_authenticated_receipts_and_blocks_raw_access(){
        let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("bound");
        let entries:Vec<_>=(1..=5).map(|i|([i;16],key(i+10).verifying_key().to_bytes())).collect();
        let roster=||Roster::new([1;16],&entries).unwrap();
        let p=plan(3);let mut receipts=Vec::new();
        for part in parts(){
            let mut store=PrepareStore::provision(&tmp.path().join(format!("p{}",part.id[0])),part.id,part.epoch,key(part.id[0])).unwrap();
            receipts.push(store.prepare(&p).unwrap());
        }
        let sign=|decision|{let r=roster();let v=p.decision_value(decision);
            (1..=3).map(|i|{let signer=[i;16];AcceptVote{signer,ballot:1,value:v,signature:key(i+10).sign(&r.accept_message(signer,1,v)).to_bytes()}}).collect::<Vec<_>>()};
        let cv=sign(Decision::Commit);let av=sign(Decision::Abort);
        let mut j=TransactionJournal::provision(&path,roster(),plan(3),enrollment()).unwrap();
        assert!(Journal::open(&path,roster()).is_err());
        assert!(TransactionJournal::open(&path,roster(),plan(4),enrollment()).is_err());
        let wrong=Enrollment::new(&parts().iter().map(|p|(p.id,p.epoch,key(p.id[0]+20).verifying_key().to_bytes())).collect::<Vec<_>>()).unwrap();
        assert!(TransactionJournal::open(&path,roster(),plan(3),wrong).is_err());
        assert!(j.publish(1,Decision::Commit,&receipts[..2],&cv).is_err());
        let mut forged=receipts.clone();forged[0].signature[0]^=1;
        assert!(j.publish(1,Decision::Commit,&forged,&cv).is_err());
        assert!(j.publish(1,Decision::Commit,&receipts,&cv[..2]).is_err());
        assert!(j.publish(1,Decision::Abort,&receipts,&av).is_err());
        assert_eq!(j.recover().unwrap(),None);
        let db=Connection::open(&path).unwrap();
        db.execute_batch("CREATE TRIGGER fail_bound BEFORE INSERT ON decision BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(j.publish(1,Decision::Commit,&receipts,&cv).is_err());
        assert_eq!(j.recover().unwrap(),None);
        db.execute_batch("DROP TRIGGER fail_bound;").unwrap();
        assert!(matches!(j.publish(1,Decision::Commit,&receipts,&cv).unwrap(),Publication::New(_)));
        drop(j);
        // Recover from the journal alone: no reads of participant DBs or caller-supplied receipts.
        for part in parts(){std::fs::remove_file(tmp.path().join(format!("p{}",part.id[0]))).unwrap();}
        let mut j=TransactionJournal::open(&path,roster(),plan(3),enrollment()).unwrap();
        assert_eq!(j.recover().unwrap(),Some(Decision::Commit));
        receipts.reverse();
        assert!(matches!(j.publish(1,Decision::Commit,&receipts,&cv).unwrap(),Publication::Replay(_)));
        assert_eq!(j.publish(1,Decision::Abort,&[],&av).unwrap(),Publication::Conflict);
        assert!(Journal::open(&path,roster()).is_err());
        let mut bytes:Vec<u8>=db.query_row("SELECT evidence FROM decision",[],|r|r.get(0)).unwrap();
        bytes[100]^=1;db.execute("UPDATE decision SET evidence=?1",[bytes]).unwrap();
        assert!(j.recover().is_err());
        drop(j);
        assert!(TransactionJournal::open(&path,roster(),plan(3),enrollment()).is_err());
        let abort_path=tmp.path().join("abort");
        let mut a=TransactionJournal::provision(&abort_path,roster(),plan(3),enrollment()).unwrap();
        assert!(matches!(a.publish(1,Decision::Abort,&[],&av).unwrap(),Publication::New(_)));drop(a);
        assert_eq!(TransactionJournal::open(&abort_path,roster(),plan(3),enrollment()).unwrap().recover().unwrap(),Some(Decision::Abort));
    }

    #[test]
    fn suppressed_and_rewritten_prepare_inserts_never_issue_receipts(){
        let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("p1");
        let part=parts()[0];let p=plan(3);
        let mut store=PrepareStore::provision(&path,part.id,part.epoch,key(1)).unwrap();
        store.db.execute_batch("CREATE TRIGGER ignore_insert BEFORE INSERT ON prepared BEGIN SELECT RAISE(IGNORE); END;").unwrap();
        assert!(store.prepare(&p).is_err());
        assert_eq!(store.db.query_row("SELECT count(*) FROM prepared",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        store.db.execute_batch("DROP TRIGGER ignore_insert; CREATE TRIGGER rewrite AFTER INSERT ON prepared BEGIN UPDATE prepared SET intent=zeroblob(32); END;").unwrap();
        assert!(store.prepare(&p).is_err());
        assert_eq!(store.db.query_row("SELECT count(*) FROM prepared",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        store.db.execute_batch("DROP TRIGGER rewrite;").unwrap();
        let receipt=store.prepare(&p).unwrap();
        assert_eq!(store.prepare(&p).unwrap().signature,receipt.signature);
        store.db.execute_batch("PRAGMA ignore_check_constraints=ON; UPDATE prepared SET plan=zeroblob(1048576);").unwrap();
        assert!(store.prepare(&p).is_err());
        store.db.execute_batch("UPDATE owner SET key=zeroblob(1048576);").unwrap();
        assert!(store.prepare(&p).is_err());drop(store);
        assert!(PrepareStore::open(&path,part.id,part.epoch,key(1)).is_err());
    }
}
