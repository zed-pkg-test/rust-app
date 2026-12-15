//! Host-only executable resource-side reservation reference.
//! Each resource owns an independent SQLite database. The trusted fixture
//! Director supplies current generations and terminal settlement authority.
//! A resource-local fence must be advanced before accepting new authority;
//! this is not a globally atomic Director takeover across independent resources.
//! This is not a production actor API, transport, distributed lock service,
//! authenticated Director capability or general multi-transaction coordinator.
use rusqlite::{Connection,OpenFlags,OptionalExtension,TransactionBehavior,params};
use std::path::Path;
type R<T>=Result<T,Box<dyn std::error::Error+Send+Sync>>;
type Id=[u8;16];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Mode{Read=1,Write=2}
struct Resource{db:Connection,id:Id}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Lease{op:Id,epoch:u64,mode:Mode}
fn epoch(b:Vec<u8>)->R<u64>{Ok(u64::from_be_bytes(b.as_slice().try_into()?))}
impl Resource{
 fn connect(path:&Path,id:Id)->R<Self>{
    if id==[0;16]{return Err("nil resource".into())}
    let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    let mode:String=db.query_row("PRAGMA journal_mode=WAL",[],|r|r.get(0))?;
    if mode!="wal"{return Err("WAL unavailable".into())}
    db.pragma_update(None,"synchronous","FULL")?;
    let sync:i64=db.pragma_query_value(None,"synchronous",|r|r.get(0))?;
    if sync!=2{return Err("FULL unavailable".into())}
    Ok(Self{db,id})
 }
 fn provision(path:&Path,id:Id,value:i64)->R<Self>{
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let mut s=Self::connect(path,id)?;
    let tx=s.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch("CREATE TABLE resource(slot INTEGER PRIMARY KEY CHECK(slot=1), id BLOB NOT NULL CHECK(length(id)=16), value INTEGER NOT NULL) STRICT;
    CREATE TABLE reservation(op BLOB PRIMARY KEY CHECK(length(op)=16), epoch BLOB NOT NULL CHECK(length(epoch)=8), mode INTEGER NOT NULL CHECK(mode IN (1,2)), status INTEGER NOT NULL CHECK(status IN (0,1)), applied INTEGER CHECK(applied IS NULL OR mode=2)) STRICT;
    CREATE UNIQUE INDEX one_active ON reservation(status) WHERE status=0;
    CREATE TABLE fence(op BLOB PRIMARY KEY CHECK(length(op)=16), epoch BLOB NOT NULL CHECK(length(epoch)=8)) STRICT;")?;
    tx.execute("INSERT INTO resource VALUES(1,?1,?2)",params![&id[..],value])?;
    tx.commit()?;Ok(s)
 }
 fn owner(db:&Connection,id:Id)->R<i64>{
    let (actual,value):(Vec<u8>,i64)=db.query_row("SELECT CASE WHEN typeof(id)='blob' AND length(id)=16 THEN id END,value FROM resource WHERE slot=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    if actual.as_slice()!=id{return Err("resource identity mismatch".into())}Ok(value)
 }
 fn open(path:&Path,id:Id)->R<Self>{
    let s=Self::connect(path,id)?;Self::owner(&s.db,id)?;Ok(s)
 }
 fn row(db:&Connection,op:Id)->R<Option<(u64,Mode,i64,Option<i64>)>>{
    let raw:Option<(Vec<u8>,i64,i64,Option<i64>)>=db.query_row("SELECT CASE WHEN typeof(epoch)='blob' AND length(epoch)=8 THEN epoch END,mode,status,applied FROM reservation WHERE op=?1",[&op[..]],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
    raw.map(|(b,m,status,a)|{
        let e=epoch(b)?;let mode=match m{1=>Mode::Read,2=>Mode::Write,_=>return Err("bad mode".into())};
        if e==0||!(0..=1).contains(&status)||mode==Mode::Read&&a.is_some(){return Err("bad reservation state".into())}
        Ok((e,mode,status,a))
    }).transpose()
 }
 fn fence(db:&Connection,op:Id)->R<Option<u64>>{
    let raw:Option<Vec<u8>>=db.query_row("SELECT CASE WHEN typeof(epoch)=\'blob\' AND length(epoch)=8 THEN epoch END FROM fence WHERE op=?1",[&op[..]],|r|r.get(0)).optional()?;
    raw.map(|b|{let e=epoch(b)?;if e==0{return Err("zero resource fence".into())}Ok(e)}).transpose()
 }
 fn advance_fence(&mut self,op:Id,next:u64)->R<()>{
    if op==[0;16]||next==0{return Err("invalid fence".into())}
    let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    Self::owner(&tx,self.id)?;
    let prior=Self::fence(&tx,op)?;
    if let Some((e,_,_,_))=Self::row(&tx,op)?{
       if !prior.is_some_and(|f|f>=e){return Err("missing or regressed resource fence".into())}
    }
    if prior.is_some_and(|old|old>next){return Err("stale fence".into())}
    if tx.execute("INSERT INTO fence VALUES(?1,?2) ON CONFLICT(op) DO UPDATE SET epoch=excluded.epoch",params![&op[..],&next.to_be_bytes()[..]])?!=1{return Err("fence not persisted".into())}
    if Self::fence(&tx,op)?!=Some(next){return Err("fence readback mismatch".into())}
    tx.commit()?;Ok(())
 }
 fn require(db:&Connection,l:Lease)->R<Option<i64>>{
    if Self::fence(db,l.op)?!=Some(l.epoch){return Err("stale resource fence".into())}
    match Self::row(db,l.op)?{Some((e,m,0,a)) if e==l.epoch&&m==l.mode=>Ok(a),_=>Err("stale or inactive reservation".into())}
 }
 fn reserve(&mut self,l:Lease)->R<bool>{
    if l.op==[0;16]||l.epoch==0{return Err("invalid lease".into())}
    let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    Self::owner(&tx,self.id)?;
    if let Some(f)=Self::fence(&tx,l.op)?{if f!=l.epoch{return Err("stale resource fence".into())}}
    if let Some((e,m,status,_))=Self::row(&tx,l.op)?{
        if status!=0||e!=l.epoch||m!=l.mode{return Err("retired, stale or conflicting lease".into())}
        Self::require(&tx,l)?;tx.commit()?;return Ok(true)
    }
    let active:i64=tx.query_row("SELECT count(*) FROM reservation WHERE status=0",[],|r|r.get(0))?;
    if active!=0{tx.commit()?;return Ok(false)}
    if Self::fence(&tx,l.op)?.is_none(){
       if tx.execute("INSERT INTO fence VALUES(?1,?2)",params![&l.op[..],&l.epoch.to_be_bytes()[..]])?!=1{return Err("fence not inserted".into())}
    }
    if tx.execute("INSERT INTO reservation VALUES(?1,?2,?3,0,NULL)",params![&l.op[..],&l.epoch.to_be_bytes()[..],l.mode as i64])?!=1{return Err("reservation not inserted".into())}
    Self::require(&tx,l)?;tx.commit()?;Ok(true)
 }
 // Trusted Director recovery supplies the new generation. Repeated adoption
 // is idempotent; a caller cannot change operation or reservation mode.
 fn adopt(&mut self,old:Lease,new_epoch:u64)->R<Lease>{
    if new_epoch<=old.epoch{return Err("generation did not advance".into())}
    let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    Self::owner(&tx,self.id)?;
    let next=Lease{epoch:new_epoch,..old};
    if Self::require(&tx,next).is_ok(){tx.commit()?;return Ok(next)}
    if Self::fence(&tx,old.op)?!=Some(new_epoch){return Err("new fence not installed".into())}
    let prior=match Self::row(&tx,old.op)?{Some((e,m,0,a)) if e==old.epoch&&m==old.mode=>a,_=>return Err("stale adoption".into())};
    if tx.execute("UPDATE reservation SET epoch=?1 WHERE op=?2 AND status=0",params![&new_epoch.to_be_bytes()[..],&old.op[..]])?!=1{return Err("adoption not persisted".into())}
    if Self::require(&tx,next)?!=prior{return Err("adoption changed applied effect".into())}tx.commit()?;Ok(next)
 }
 fn sample(&mut self,l:Lease)->R<i64>{
    if l.mode!=Mode::Read{return Err("not a read reservation".into())}
    let tx=self.db.transaction()?;
    Self::require(&tx,l)?;let v=Self::owner(&tx,self.id)?;tx.commit()?;Ok(v)
 }
 // Fixture-only: caller has already established the immutable COMMIT and
 // authenticated current authority. No timeout or lease expiry can apply.
 fn apply(&mut self,l:Lease,delta:i64)->R<bool>{
    if l.mode!=Mode::Write{return Err("not a write reservation".into())}
    let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let before=Self::owner(&tx,self.id)?;
    if let Some(prior)=Self::require(&tx,l)?{
        if prior!=delta{return Err("conflicting effect replay".into())}tx.commit()?;return Ok(false)
    }
    let after=before.checked_add(delta).ok_or("value overflow")?;
    if tx.execute("UPDATE resource SET value=?1 WHERE slot=1",[after])?!=1||
       tx.execute("UPDATE reservation SET applied=?1 WHERE op=?2 AND status=0",params![delta,&l.op[..]])?!=1{return Err("effect not persisted".into())}
    if Self::owner(&tx,self.id)?!=after||Self::require(&tx,l)?!=Some(delta){return Err("effect readback mismatch".into())}
    tx.commit()?;Ok(true)
 }
 // Fixture-only terminal authority supplied only after all participants
 // settle, or after a durable abort with no applied effects.
 fn retire(&mut self,l:Lease,committed:bool)->R<()>{
    let tx=self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    Self::owner(&tx,self.id)?;
    if Self::fence(&tx,l.op)?!=Some(l.epoch){return Err("stale retirement fence".into())}
    if let Some((e,m,1,a))=Self::row(&tx,l.op)?{
        if e==l.epoch&&m==l.mode&&(m==Mode::Read||a.is_some()==committed){tx.commit()?;return Ok(())}
        return Err("retired lease mismatch".into())
    }
    let applied=Self::require(&tx,l)?;
    if l.mode==Mode::Write&&applied.is_some()!=committed{return Err("unsettled write".into())}
    if tx.execute("UPDATE reservation SET status=1 WHERE op=?1 AND status=0",[&l.op[..]])?!=1{return Err("retirement not persisted".into())}
    if Self::fence(&tx,l.op)?!=Some(l.epoch)||Self::row(&tx,l.op)?!=Some((l.epoch,l.mode,1,applied)){return Err("retirement readback mismatch".into())}
    tx.commit()?;Ok(())
 }
}
#[test]
fn independent_resources_recover_partial_reservations_and_prevent_torn_reads(){
 let tmp=tempfile::tempdir().unwrap();let pa=tmp.path().join("a");let pb=tmp.path().join("b");
 let mut a=Resource::provision(&pa,[1;16],100).unwrap();let mut b=Resource::provision(&pb,[2;16],0).unwrap();
 let r=Lease{op:[3;16],epoch:1,mode:Mode::Read};let w=Lease{op:[4;16],epoch:1,mode:Mode::Write};
 // Partial read reservation survives loss of its coordinator handle.
 assert!(a.reserve(r).unwrap());drop(a);drop(b);
 let mut a=Resource::open(&pa,[1;16]).unwrap();let mut b=Resource::open(&pb,[2;16]).unwrap();
 assert!(!a.reserve(w).unwrap());
 a.advance_fence(r.op,2).unwrap();assert!(a.sample(r).is_err());assert!(a.retire(r,true).is_err());
 let nr=a.adopt(r,2).unwrap();assert!(a.sample(r).is_err());assert!(a.retire(r,true).is_err());
 assert!(b.reserve(nr).unwrap());assert_eq!((a.sample(nr).unwrap(),b.sample(nr).unwrap()),(100,0));
 a.retire(nr,true).unwrap();b.retire(nr,true).unwrap();assert!(a.reserve(r).is_err());assert!(a.reserve(nr).is_err());
 // Canonical order A then B. A participant effect cannot expose a torn read
 // because all read admission requires a complete reservation set.
 assert!(a.reserve(w).unwrap());assert!(b.reserve(w).unwrap());
 assert!(a.apply(w,-60).unwrap());assert!(!a.apply(w,-60).unwrap());assert!(a.apply(w,-59).is_err());
 let read2=Lease{op:[5;16],epoch:1,mode:Mode::Read};
 assert!(!a.reserve(read2).unwrap());assert!(!b.reserve(read2).unwrap());assert!(b.retire(w,true).is_err());
 drop(a);drop(b);
 let mut a=Resource::open(&pa,[1;16]).unwrap();let mut b=Resource::open(&pb,[2;16]).unwrap();
 a.advance_fence(w.op,u64::MAX).unwrap();b.advance_fence(w.op,u64::MAX).unwrap();
 assert!(a.apply(w,-60).is_err());assert!(b.apply(w,60).is_err());
 let nw=a.adopt(w,u64::MAX).unwrap();b.adopt(w,u64::MAX).unwrap();
 assert!(a.apply(w,-60).is_err());assert!(b.apply(w,60).is_err());
 assert!(!a.apply(nw,-60).unwrap());assert!(b.apply(nw,60).unwrap());
 a.retire(nw,true).unwrap();b.retire(nw,true).unwrap();
 assert!(a.reserve(read2).unwrap());assert!(b.reserve(read2).unwrap());
 assert_eq!((a.sample(read2).unwrap(),b.sample(read2).unwrap()),(40,60));
 assert!(a.reserve(w).is_err());assert!(b.adopt(nw,1).is_err());
 assert!(Resource::open(&pa,[2;16]).is_err());
 println!("DURABLE_RESOURCE_RESERVATION_PASS resources=2 partial_recovery=1 stale_rejected=1 exact_effect_replay=1 guest_atto=0");
}
#[test]
fn suppressed_reservation_and_effect_writes_do_not_succeed(){
 let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("resource");
 let mut a=Resource::provision(&path,[1;16],100).unwrap();let w=Lease{op:[4;16],epoch:1,mode:Mode::Write};
 a.db.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON reservation BEGIN SELECT RAISE(IGNORE); END;").unwrap();
 assert!(a.reserve(w).is_err());assert!(Resource::row(&a.db,w.op).unwrap().is_none());
 a.db.execute_batch("DROP TRIGGER fail;").unwrap();assert!(a.reserve(w).unwrap());
 a.db.execute_batch("CREATE TRIGGER fail BEFORE UPDATE OF applied ON reservation BEGIN SELECT RAISE(IGNORE); END;").unwrap();
 assert!(a.apply(w,-60).is_err());assert_eq!(Resource::owner(&a.db,a.id).unwrap(),100);
 assert_eq!(Resource::require(&a.db,w).unwrap(),None);
 a.db.execute_batch("DROP TRIGGER fail;").unwrap();
 assert!(a.apply(w,-60).unwrap());a.retire(w,true).unwrap();
}

#[test]
fn fence_installation_survives_crash_before_adoption(){
 let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("r");
 let mut a=Resource::provision(&path,[1;16],100).unwrap();let w=Lease{op:[4;16],epoch:1,mode:Mode::Write};
 assert!(a.reserve(w).unwrap());assert!(a.adopt(w,2).is_err());
 a.advance_fence(w.op,2).unwrap();drop(a);
 let mut a=Resource::open(&path,[1;16]).unwrap();
 assert!(a.apply(w,-60).is_err());assert!(a.retire(w,false).is_err());assert!(a.reserve(w).is_err());assert!(a.advance_fence(w.op,1).is_err());
 let nw=a.adopt(w,2).unwrap();assert_eq!(a.adopt(w,2).unwrap(),nw);assert!(a.apply(nw,-60).unwrap());
 a.retire(nw,true).unwrap();assert!(a.retire(w,true).is_err());
 println!("RESOURCE_FENCE_INSTALL_PASS stale_before_adoption=1 durable_restart=1 guest_atto=0");
}

#[test]
fn missing_zero_or_regressed_fence_does_not_admit_or_recreate_authority(){
 for ddl in ["DELETE FROM fence","UPDATE fence SET epoch=zeroblob(8)","UPDATE fence SET epoch=x'0000000000000001'"]{
  let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("r");
  let mut a=Resource::provision(&path,[1;16],100).unwrap();let w=Lease{op:[4;16],epoch:2,mode:Mode::Write};
  assert!(a.reserve(w).unwrap());a.db.execute_batch(ddl).unwrap();drop(a);
  let mut a=Resource::open(&path,[1;16]).unwrap();
  assert!(a.reserve(w).is_err());assert!(a.apply(w,-60).is_err());assert!(a.retire(w,false).is_err());
  assert!(a.advance_fence(w.op,3).is_err());assert!(a.adopt(w,3).is_err());
  assert_eq!(Resource::owner(&a.db,a.id).unwrap(),100);
 }
}
#[test]
fn adoption_must_preserve_applied_effect(){
 let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("r");
 let mut a=Resource::provision(&path,[1;16],100).unwrap();let w=Lease{op:[4;16],epoch:1,mode:Mode::Write};
 assert!(a.reserve(w).unwrap());assert!(a.apply(w,-60).unwrap());a.advance_fence(w.op,2).unwrap();
 a.db.execute_batch("CREATE TRIGGER fail AFTER UPDATE OF epoch ON reservation BEGIN UPDATE reservation SET applied=NULL; END;").unwrap();
 assert!(a.adopt(w,2).is_err());assert_eq!(Resource::row(&a.db,w.op).unwrap(),Some((1,Mode::Write,0,Some(-60))));
 a.db.execute_batch("DROP TRIGGER fail;").unwrap();let nw=a.adopt(w,2).unwrap();
 assert!(!a.apply(nw,-60).unwrap());assert_eq!(Resource::owner(&a.db,a.id).unwrap(),40);
}

// Host fixture: pinned Director key; signature binds exact resource, operation,
// generation, mode and delta. Issuer must independently establish COMMIT.
// Resource-local durable fence still rejects superseded signed authority.
#[derive(Clone)]
struct EffectAuthority{resource:Id,lease:Lease,delta:i64,signature:[u8;64]}
impl EffectAuthority{
 fn message(&self)->Vec<u8>{
    let mut b=b"atto-resource-effect-fixture-v1\0".to_vec();
    b.extend(self.resource);b.extend(self.lease.op);b.extend(self.lease.epoch.to_be_bytes());
    b.push(self.lease.mode as u8);b.extend(self.delta.to_be_bytes());b
 }
 fn issue(key:&ed25519_dalek::SigningKey,resource:Id,lease:Lease,delta:i64)->Self{
    use ed25519_dalek::Signer;
    let mut a=Self{resource,lease,delta,signature:[0;64]};a.signature=key.sign(&a.message()).to_bytes();a
 }
}
impl Resource{
 fn apply_authorized(&mut self,a:&EffectAuthority,director:&ed25519_dalek::VerifyingKey)->R<bool>{
    if a.resource!=self.id||a.lease.mode!=Mode::Write||a.lease.epoch==0||a.lease.op==[0;16]{
        return Err("invalid resource authority".into())
    }
    director.verify_strict(&a.message(),&ed25519_dalek::Signature::from_bytes(&a.signature))?;
    self.apply(a.lease,a.delta)
 }
}
#[test]
fn signed_effect_authority_is_resource_and_generation_bound(){
 use ed25519_dalek::SigningKey;
 let key=SigningKey::from_bytes(&[90;32]);let director=key.verifying_key();
 let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("r");
 let mut a=Resource::provision(&path,[1;16],100).unwrap();
 let w=Lease{op:[4;16],epoch:1,mode:Mode::Write};assert!(a.reserve(w).unwrap());
 let signed=EffectAuthority::issue(&key,a.id,w,-7);
 let mut bad=signed.clone();bad.delta=-8;assert!(a.apply_authorized(&bad,&director).is_err());
 bad=signed.clone();bad.lease.op=[5;16];assert!(a.apply_authorized(&bad,&director).is_err());
 bad=signed.clone();bad.lease.epoch=2;assert!(a.apply_authorized(&bad,&director).is_err());
 bad=signed.clone();bad.lease.mode=Mode::Read;assert!(a.apply_authorized(&bad,&director).is_err());
 let foreign=EffectAuthority::issue(&key,[2;16],w,-7);assert!(a.apply_authorized(&foreign,&director).is_err());
 let forged=EffectAuthority::issue(&SigningKey::from_bytes(&[91;32]),a.id,w,-7);assert!(a.apply_authorized(&forged,&director).is_err());
 for bit in 0..512{let mut bad=signed.clone();bad.signature[bit/8]^=1<<(bit%8);assert!(a.apply_authorized(&bad,&director).is_err())}
 assert_eq!(Resource::owner(&a.db,a.id).unwrap(),100);
 assert!(a.apply_authorized(&signed,&director).unwrap());
 assert!(!a.apply_authorized(&signed,&director).unwrap());
 a.advance_fence(w.op,u64::MAX).unwrap();drop(a);
 let mut a=Resource::open(&path,[1;16]).unwrap();
 assert!(a.apply_authorized(&signed,&director).is_err());
 let next=a.adopt(w,u64::MAX).unwrap();
 assert!(a.apply_authorized(&signed,&director).is_err());
 let new=EffectAuthority::issue(&key,a.id,next,-7);
 assert!(!a.apply_authorized(&new,&director).unwrap());
 assert!(a.apply_authorized(&EffectAuthority::issue(&key,a.id,next,-8),&director).is_err());
 assert_eq!(Resource::owner(&a.db,a.id).unwrap(),93);
 println!("RESOURCE_SIGNED_AUTHORITY_PASS bitflips=512 stale=2 replay=2 guest_atto=0");
}
