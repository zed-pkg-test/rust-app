//! Fixed-roster, single-slot crash-fault acceptor reference, not Raft.
//! Unique ballot ownership and trusted directory/key enrollment are assumed.
//! No external rollback anchor or network service.
use super::{Id,Value,Prior,PrepareVote,AcceptVote,Roster};
use ed25519_dalek::{Signer,SigningKey};
use rusqlite::{Connection,OpenFlags,TransactionBehavior,params};
use std::{path::Path,time::Duration};
type R<T>=Result<T,Box<dyn std::error::Error+Send+Sync>>;
pub struct Acceptor{db:Connection,roster:Roster,id:Id,key:SigningKey}
impl Acceptor{
    fn connect(path:&Path,roster:Roster,id:Id,key:SigningKey)->R<Self>{
        if roster.members.get(&id)!=Some(&key.verifying_key()){return Err("unenrolled signer".into())}
        let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::from_secs(5))?;
        let mode:String=db.query_row("PRAGMA journal_mode=WAL",[],|r|r.get(0))?;
        if mode!="wal"{return Err("WAL unavailable".into())}
        db.pragma_update(None,"synchronous","FULL")?;
        let sync:i64=db.pragma_query_value(None,"synchronous",|r|r.get(0))?;
        if sync!=2{return Err("FULL unavailable".into())}
        Ok(Self{db,roster,id,key})
    }
    pub fn provision(path:&Path,roster:Roster,id:Id,key:SigningKey)->R<Self>{
        if roster.members.get(&id)!=Some(&key.verifying_key()){return Err("unenrolled signer".into())}
        let mut o=std::fs::OpenOptions::new();o.create_new(true).write(true);
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;o.mode(0o600);}
        o.open(path)?;
        let mut s=Self::connect(path,roster,id,key)?;
        let tx=s.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("CREATE TABLE state(slot INTEGER PRIMARY KEY CHECK(slot=1),domain BLOB NOT NULL CHECK(length(domain)=16),roster BLOB NOT NULL CHECK(length(roster)=32),signer BLOB NOT NULL CHECK(length(signer)=16),promise BLOB NOT NULL CHECK(length(promise)=8),accepted BLOB CHECK(accepted IS NULL OR length(accepted)=8),value BLOB CHECK(value IS NULL OR length(value)=32),CHECK((accepted IS NULL)=(value IS NULL))) STRICT;")?;
        tx.execute("INSERT INTO state VALUES(1,?1,?2,?3,?4,NULL,NULL)",params![&s.roster.domain[..],&s.roster.digest()[..],&s.id[..],&0u64.to_be_bytes()[..]])?;
        tx.commit()?;Ok(s)
    }
    fn read(db:&Connection,r:&Roster,id:Id)->R<(u64,Option<Prior>)>{
        type Row=(Vec<u8>,Vec<u8>,Vec<u8>,Vec<u8>,Option<Vec<u8>>,Option<Vec<u8>>);
        let (d,h,i,p,a,v):Row=db.query_row("SELECT CASE WHEN typeof(domain)='blob' AND length(domain)=16 THEN domain END,
            CASE WHEN typeof(roster)='blob' AND length(roster)=32 THEN roster END,
            CASE WHEN typeof(signer)='blob' AND length(signer)=16 THEN signer END,
            CASE WHEN typeof(promise)='blob' AND length(promise)=8 THEN promise END,
            CASE WHEN accepted IS NULL THEN NULL WHEN typeof(accepted)='blob' AND length(accepted)=8 THEN accepted ELSE x'' END,
            CASE WHEN value IS NULL THEN NULL WHEN typeof(value)='blob' AND length(value)=32 THEN value ELSE x'' END
            FROM state WHERE slot=1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
        if d.as_slice()!=r.domain||h.as_slice()!=r.digest()||i.as_slice()!=id{return Err("enrollment mismatch".into())}
        let promise=u64::from_be_bytes(p.as_slice().try_into()?);
        let prior=match(a,v){
            (None,None)=>None,
            (Some(a),Some(v))=>{let b=u64::from_be_bytes(a.as_slice().try_into()?);
                if b==0||b>promise{return Err("invalid accepted ballot".into())}
                Some(Prior{ballot:b,value:v.as_slice().try_into()?})},
            _=>return Err("incomplete accepted state".into())
        };Ok((promise,prior))
    }
    pub fn open(path:&Path,roster:Roster,id:Id,key:SigningKey)->R<Self>{
        let s=Self::connect(path,roster,id,key)?;Self::read(&s.db,&s.roster,s.id)?;Ok(s)
    }
    pub fn prepare(&mut self,ballot:u64)->R<PrepareVote>{
        if ballot==0{return Err("zero ballot".into())}
        let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (promise,prior)=Self::read(&tx,&self.roster,self.id)?;
        if ballot<promise{return Err("stale ballot".into())}
        if tx.execute("UPDATE state SET promise=?1 WHERE slot=1",[&ballot.to_be_bytes()[..]])?!=1{return Err("promise not persisted".into())}
        if Self::read(&tx,&self.roster,self.id)?!=(ballot,prior){return Err("promise readback mismatch".into())}
        tx.commit()?;
        Ok(PrepareVote{signer:self.id,ballot,prior,signature:self.key.sign(&self.roster.prepare_message(self.id,ballot,prior)).to_bytes()})
    }
    pub fn accept(&mut self,ballot:u64,value:Value,proof:&[PrepareVote])->R<AcceptVote>{
        if self.roster.select(ballot,proof,value).map_err(|e|format!("{e:?}"))?!=value{return Err("must adopt highest prior".into())}
        let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (promise,prior)=Self::read(&tx,&self.roster,self.id)?;
        if ballot!=promise{return Err("missing current local promise".into())}
        if prior.is_some_and(|p|p.ballot==ballot&&p.value!=value){return Err("same-ballot conflict".into())}
        if tx.execute("UPDATE state SET accepted=?1,value=?2 WHERE slot=1",params![&ballot.to_be_bytes()[..],&value[..]])?!=1{return Err("acceptance not persisted".into())}
        if Self::read(&tx,&self.roster,self.id)?!=(ballot,Some(Prior{ballot,value})){return Err("acceptance readback mismatch".into())}
        tx.commit()?;
        Ok(AcceptVote{signer:self.id,ballot,value,signature:self.key.sign(&self.roster.accept_message(self.id,ballot,value)).to_bytes()})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::decision_journal::{Journal,Publication};
    fn key(i:u8)->SigningKey{SigningKey::from_bytes(&[i;32])}
    fn roster()->Roster{Roster::new([7;16],&(1..=5).map(|i|([i;16],key(i).verifying_key().to_bytes())).collect::<Vec<_>>()).unwrap()}
    fn open(root:&Path,i:u8)->Acceptor{Acceptor::open(&root.join(format!("v{i}")),roster(),[i;16],key(i)).unwrap()}
    #[test]
    fn durable_five_voter_partition_and_takeover(){
        let root=tempfile::tempdir().unwrap();let root=root.path();
        for i in 1..=5{Acceptor::provision(&root.join(format!("v{i}")),roster(),[i;16],key(i)).unwrap();}
        let first:Vec<_>=(1..=3).map(|i|open(root,i).prepare(1).unwrap()).collect();
        assert!(open(root,1).accept(1,[8;32],&first[..2]).is_err());
        let votes:Vec<_>=(1..=3).map(|i|open(root,i).accept(1,[8;32],&first).unwrap()).collect();
        assert!(roster().certify(1,[8;32],&votes[..2]).is_err());
        assert!(roster().certify(1,[8;32],&votes).is_ok());
        assert!(open(root,1).accept(1,[9;32],&first).is_err());
        // Only the intersection voter 3, and previously partitioned 4/5,
        // answer a higher ballot. The prior accepted value must survive.
        let second:Vec<_>=(3..=5).map(|i|open(root,i).prepare(u64::MAX).unwrap()).collect();
        assert_eq!(roster().select(u64::MAX,&second,[9;32]),Ok([8;32]));
        assert!(open(root,3).prepare(1).is_err());
        assert!(open(root,3).accept(1,[8;32],&first).is_err());
        assert!(open(root,4).accept(u64::MAX,[9;32],&second).is_err());
        let mut bad=second.clone();bad[1].signature[0]^=1;
        assert!(open(root,4).accept(u64::MAX,[8;32],&bad).is_err());
        let next:Vec<_>=(3..=5).map(|i|open(root,i).accept(u64::MAX,[8;32],&second).unwrap()).collect();
        let path=root.join("decision");let mut j=Journal::provision(&path,roster()).unwrap();
        assert!(matches!(j.publish(1,[8;32],&votes).unwrap(),Publication::New(_)));
        assert!(matches!(j.publish(u64::MAX,[8;32],&next).unwrap(),Publication::Replay(_)));
        assert!(Acceptor::open(&root.join("v1"),roster(),[2;16],key(2)).is_err());
        assert!(Acceptor::open(&root.join("missing"),roster(),[1;16],key(1)).is_err());
        println!("FIVE_VOTER_DURABLE_PASS voters=5 quorum=3 takeover=1 guest_atto=0");
    }
    #[test]
    fn failed_commits_do_not_issue_votes(){
        let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("v1");
        let mut a=Acceptor::provision(&path,roster(),[1;16],key(1)).unwrap();
        a.db.execute_batch("CREATE TRIGGER fail BEFORE UPDATE ON state BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(a.prepare(1).is_err());
        assert_eq!(Acceptor::read(&a.db,&a.roster,a.id).unwrap(),(0,None));
        a.db.execute_batch("DROP TRIGGER fail;").unwrap();
        let mut proof=vec![a.prepare(1).unwrap()];
        for i in 2..=3{let mut b=Acceptor::provision(&tmp.path().join(format!("v{i}")),roster(),[i;16],key(i)).unwrap();proof.push(b.prepare(1).unwrap());}
        a.db.execute_batch("CREATE TRIGGER fail BEFORE UPDATE ON state BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(a.accept(1,[8;32],&proof).is_err());
        assert_eq!(Acceptor::read(&a.db,&a.roster,a.id).unwrap(),(1,None));
        a.db.execute_batch("DROP TRIGGER fail;").unwrap();
        assert!(a.accept(1,[8;32],&proof).is_ok());
    }

    #[test]
    fn ignored_or_rewritten_updates_never_issue_votes(){
        let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("v1");
        let mut a=Acceptor::provision(&path,roster(),[1;16],key(1)).unwrap();
        a.db.execute_batch("CREATE TRIGGER ignore_update BEFORE UPDATE ON state BEGIN SELECT RAISE(IGNORE); END;").unwrap();
        assert!(a.prepare(1).is_err());
        assert_eq!(Acceptor::read(&a.db,&a.roster,a.id).unwrap(),(0,None));
        a.db.execute_batch("DROP TRIGGER ignore_update;").unwrap();
        let mut proof=vec![a.prepare(1).unwrap()];
        for i in 2..=3{let mut b=Acceptor::provision(&tmp.path().join(format!("v{i}")),roster(),[i;16],key(i)).unwrap();proof.push(b.prepare(1).unwrap());}
        a.db.execute_batch("CREATE TRIGGER ignore_update BEFORE UPDATE ON state BEGIN SELECT RAISE(IGNORE); END;").unwrap();
        assert!(a.accept(1,[8;32],&proof).is_err());
        a.db.execute_batch("DROP TRIGGER ignore_update; CREATE TRIGGER rewrite AFTER UPDATE OF accepted ON state BEGIN UPDATE state SET value=zeroblob(32) WHERE slot=1; END;").unwrap();
        assert!(a.accept(1,[8;32],&proof).is_err());
        assert_eq!(Acceptor::read(&a.db,&a.roster,a.id).unwrap(),(1,None));
        a.db.execute_batch("DROP TRIGGER rewrite;").unwrap();
        assert!(a.accept(1,[8;32],&proof).is_ok());
    }
    #[test]
    fn malformed_storage_fields_fail_closed(){
        for column in ["domain","roster","signer","promise","accepted","value"]{
            let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("v1");
            let mut a=Acceptor::provision(&path,roster(),[1;16],key(1)).unwrap();
            a.db.execute_batch("PRAGMA ignore_check_constraints=ON;").unwrap();
            a.db.execute(&format!("UPDATE state SET {column}=zeroblob(1048576) WHERE slot=1"),[]).unwrap();
            assert!(a.prepare(2).is_err());
            drop(a);assert!(Acceptor::open(&path,roster(),[1;16],key(1)).is_err());
        }
    }
}
