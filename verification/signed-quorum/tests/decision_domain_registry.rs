//! Candidate local durable decision-domain enrollment witness.
//! Unique externally provisioned namespace, intact authority, no Raft or guest.
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use signed_quorum_reference::{AcceptVote, Roster, decision_journal::{Journal, Publication}};
use ed25519_dalek::{Signer, SigningKey};
use std::{path::Path, time::Duration, sync::{Arc,Barrier}};
type R<T> = Result<T,Box<dyn std::error::Error+Send+Sync>>;
type Id=[u8;16];
type Hash=[u8;32];

fn domain(ns:[u8;8], seq:u64)->Id{
    let mut out=[0;16];out[..8].copy_from_slice(&ns);out[8..].copy_from_slice(&seq.to_be_bytes());out
}
fn connect(path:&Path)->R<Connection>{
    let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.busy_timeout(Duration::from_secs(5))?;
    let mode:String=db.query_row("PRAGMA journal_mode=WAL",[],|r|r.get(0))?;
    if mode!="wal"{return Err("WAL unavailable".into())}
    db.pragma_update(None,"synchronous","FULL")?;
    Ok(db)
}
fn provision(path:&Path,ns:[u8;8])->R<()>{
    if ns==[0;8]{return Err("zero namespace".into())}
    std::fs::OpenOptions::new().create_new(true).write(true).open(path)?;
    let mut db=connect(path)?;
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch("CREATE TABLE authority(slot INTEGER PRIMARY KEY CHECK(slot=1),ns BLOB NOT NULL CHECK(length(ns)=8), high BLOB NOT NULL CHECK(length(high)=8)) STRICT;
      CREATE TABLE enrollment(tenant BLOB NOT NULL CHECK(length(tenant)=16),tx BLOB NOT NULL CHECK(length(tx)=16), intent BLOB NOT NULL CHECK(length(intent)=32),seq BLOB NOT NULL UNIQUE CHECK(length(seq)=8),PRIMARY KEY(tenant,tx)) STRICT;")?;
    tx.execute("INSERT INTO authority VALUES(1,?1,?2)",params![&ns[..],&[0u8;8][..]])?;
    tx.commit()?;Ok(())
}
fn checked_high(db:&Connection,ns:[u8;8],floor:u64)->R<u64>{
    let (stored,high):(Vec<u8>,Vec<u8>)=db.query_row("SELECT ns,high FROM authority WHERE slot=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let high=u64::from_be_bytes(high.as_slice().try_into()?);
    let (count,min,max):(u64,Option<Vec<u8>>,Option<Vec<u8>>)=db.query_row("SELECT count(*),min(seq),max(seq) FROM enrollment",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    // Dense immutable history: no reclamation/compaction in this fixture.
    if stored.as_slice()!=ns||high<floor||count!=high||
      (high>0&&(min.as_deref()!=Some(&1u64.to_be_bytes()[..])||max.as_deref()!=Some(&high.to_be_bytes()[..]))) {
        return Err("namespace, high-water or retained history mismatch".into())
    }
    Ok(high)
}
fn allocate(path:&Path,ns:[u8;8],floor:u64,tenant:Id,txid:Id,intent:Hash)->R<Id>{
    if ns==[0;8]||tenant==[0;16]||txid==[0;16]{return Err("invalid identity".into())}
    let mut db=connect(path)?;
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let high=checked_high(&tx,ns,floor)?;
    let old:Option<(Vec<u8>,Vec<u8>)>=tx.query_row("SELECT intent,seq FROM enrollment WHERE tenant=?1 AND tx=?2",params![&tenant[..],&txid[..]],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let seq=if let Some((old_intent,seq))=old{
        if old_intent.as_slice()!=intent{return Err("transaction identity collision".into())}
        u64::from_be_bytes(seq.as_slice().try_into()?)
    }else{
        let next=high.checked_add(1).ok_or("sequence exhausted")?;
        tx.execute("INSERT INTO enrollment VALUES(?1,?2,?3,?4)",params![&tenant[..],&txid[..],&intent[..],&next.to_be_bytes()[..]])?;
        tx.execute("UPDATE authority SET high=?1 WHERE slot=1",[&next.to_be_bytes()[..]])?;
        next
    };
    tx.commit()?;Ok(domain(ns,seq))
}
fn roster(d:Id)->(Roster,Vec<SigningKey>){
    let keys:Vec<_>=(1..=3).map(|i|SigningKey::from_bytes(&[i;32])).collect();
    let entries:Vec<_>=keys.iter().enumerate().map(|(i,k)|([(i+1)as u8;16],k.verifying_key().to_bytes())).collect();
    (Roster::new(d,&entries).unwrap(),keys)
}
fn votes(r:&Roster,k:&[SigningKey],value:Hash)->Vec<AcceptVote>{
    (0..2).map(|i|{let signer=[(i+1)as u8;16];AcceptVote{signer,ballot:1,value,signature:k[i].sign(&r.accept_message(signer,1,value)).to_bytes()}}).collect()
}
#[test]
fn scope_collision_and_signed_journal_replay(){
    let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("enrollment");
    let ns=[9;8];provision(&path,ns).unwrap();
    let a=allocate(&path,ns,0,[1;16],[2;16],[3;32]).unwrap();
    assert_eq!(a,domain(ns,1));
    assert_eq!(allocate(&path,ns,1,[1;16],[2;16],[3;32]).unwrap(),a);
    assert!(allocate(&path,ns,1,[1;16],[2;16],[4;32]).is_err());
    let b=allocate(&path,ns,1,[2;16],[2;16],[3;32]).unwrap();
    assert_eq!(b,domain(ns,2));
    let (ra,k)=roster(a);let (rb,_)=roster(b);
    let v=[8;32];let av=votes(&ra,&k,v);
    assert!(rb.certify(1,v,&av).is_err());
    let p=tmp.path().join("decision");
    let mut j=Journal::provision(&p,ra).unwrap();
    assert!(matches!(j.publish(1,v,&av).unwrap(),Publication::New(_)));
    drop(j);assert!(Journal::open(&p,rb).is_err());
    assert!(Journal::open(&p,roster(a).0).unwrap().recover().unwrap().is_some());
    assert!(allocate(&path,[8;8],2,[1;16],[2;16],[3;32]).is_err());
    assert!(allocate(&path,ns,3,[1;16],[2;16],[3;32]).is_err());
    // Deleted identity must not be re-enrolled as a different decision domain.
    let db=connect(&path).unwrap();db.execute("DELETE FROM enrollment WHERE tenant=?1",[&[1u8;16][..]]).unwrap();drop(db);
    assert!(allocate(&path,ns,2,[1;16],[2;16],[3;32]).is_err());
    assert_eq!(u64::MAX.checked_add(1),None);
    assert_ne!(domain([1;8],u64::MAX),domain([2;8],u64::MAX));
}
#[test]
fn concurrent_allocations_and_identity_replay(){
    for same in [true,false]{
        for _ in 0..16{
            let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("registry");
            provision(&path,[9;8]).unwrap();let gate=Arc::new(Barrier::new(2));
            let hs:Vec<_>=(0..2u8).map(|i|{
                let p=path.clone();let g=gate.clone();
                std::thread::spawn(move||{g.wait();allocate(&p,[9;8],0,[1;16],[if same{2}else{2+i};16],[3;32]).unwrap()})
            }).collect();
            let mut ids:Vec<_>=hs.into_iter().map(|h|h.join().unwrap()).collect();ids.sort();
            assert_eq!(ids,vec![domain([9;8],1),domain([9;8],if same{1}else{2})]);
            assert_eq!(checked_high(&connect(&path).unwrap(),[9;8],0).unwrap(),if same{1}else{2});
        }
    }
    println!("DOMAIN_REGISTRY_HOST_PASS contention=32 guest_atto=0");
}
