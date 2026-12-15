//! Host-only composition of the existing signed decision journal with
//! independently persisted prepare evidence. Direct trusted local reads stand
//! in for the remote provider; no Raft, slot allocation or application effects.
use super::{BindingError, Decision, Participant, Plan, Prepared};
use crate::{AcceptVote, Roster, decision_journal::{Journal, Publication}};
use ed25519_dalek::{Signer, SigningKey};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::path::{Path, PathBuf};

fn roster(n: u8) -> (Roster, Vec<SigningKey>) {
    let keys: Vec<_> = (1..=n).map(|i| SigningKey::from_bytes(&[i;32])).collect();
    let entries: Vec<_> = keys.iter().enumerate().map(|(i,k)|
        ([(i+1) as u8;16],k.verifying_key().to_bytes())).collect();
    (Roster::new([9;16], &entries).unwrap(), keys)
}

fn parts(n: u8) -> Vec<Participant> {
    (1..=n).map(|i| Participant {
        id:[i;16],epoch:u64::MAX-u64::from(i),intent:[i+10;32]
    }).collect()
}

fn part_path(root: &Path, p: &Participant) -> PathBuf {
    // The trusted fixture inventory defines the paths, not incoming receipts.
    root.join(format!("participant-{}.db",p.id[0]))
}

fn provision(root: &Path, p: &Participant, plan: &Plan) {
    let path=part_path(root,p);
    std::fs::OpenOptions::new().write(true).create_new(true).open(&path).unwrap();
    let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    let mode: String=db.query_row("PRAGMA journal_mode=WAL",[],|r|r.get(0)).unwrap();
    assert_eq!(mode,"wal");
    db.pragma_update(None,"synchronous","FULL").unwrap();
    db.execute_batch("CREATE TABLE prepared(
        slot INTEGER PRIMARY KEY CHECK(slot=1),
        plan BLOB NOT NULL CHECK(length(plan)=32),
        id BLOB NOT NULL CHECK(length(id)=16),
        epoch BLOB NOT NULL CHECK(length(epoch)=8),
        intent BLOB NOT NULL CHECK(length(intent)=32)) STRICT;").unwrap();
    db.execute("INSERT INTO prepared VALUES(1,?1,?2,?3,?4)",
        params![&plan.digest()[..],&p.id[..],&p.epoch.to_be_bytes()[..],&p.intent[..]]).unwrap();
}

fn collect(root: &Path, plan: &Plan) -> Result<Vec<Prepared>,String> {
    let mut out=Vec::new();
    for p in &plan.participants {
        let db=Connection::open_with_flags(part_path(root,p),OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        type Row=(Vec<u8>,Vec<u8>,Vec<u8>,Vec<u8>);
        let row:Option<Row>=db.query_row(
            "SELECT CASE WHEN typeof(plan)='blob' AND length(plan)=32 THEN plan END,
                    CASE WHEN typeof(id)='blob' AND length(id)=16 THEN id END,
                    CASE WHEN typeof(epoch)='blob' AND length(epoch)=8 THEN epoch END,
                    CASE WHEN typeof(intent)='blob' AND length(intent)=32 THEN intent END
             FROM prepared WHERE slot=1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))
            .optional().map_err(|e|e.to_string())?;
        let (scope,id,epoch,intent)=row.ok_or("missing prepare")?;
        out.push(Prepared{
            plan_digest:scope.try_into().map_err(|_|"plan length")?,
            participant:Participant {
                id:id.try_into().map_err(|_|"id length")?,
                epoch:u64::from_be_bytes(epoch.try_into().map_err(|_|"epoch length")?),
                intent:intent.try_into().map_err(|_|"intent length")?
            }
        });
    }
    plan.check_prepares(&out).map_err(|e|format!("{e:?}"))?;
    Ok(out)
}

fn votes(roster: &Roster, keys: &[SigningKey], plan: &Plan, decision: Decision) -> Vec<AcceptVote> {
    let ballot=u64::MAX;
    let value=plan.decision_value(decision);
    keys.iter().enumerate().take(keys.len()/2+1).map(|(i,k)|{
        let signer=[(i+1)as u8;16];
        AcceptVote{signer,ballot,value,signature:k.sign(&roster.accept_message(signer,ballot,value)).to_bytes()}
    }).collect()
}

// The fixture only exposes this composed path to the transaction coordinator.
// The general-purpose Journal API is deliberately unchanged.
fn publish(root:&Path, plan:&Plan, roster:&Roster, journal:&mut Journal,
           decision:Decision, votes:&[AcceptVote]) -> Result<Publication,String> {
    let prepares=if decision==Decision::Commit {collect(root,plan)?} else {Vec::new()};
    plan.certify(roster,u64::MAX,decision,&prepares,votes).map_err(|e|format!("{e:?}"))?;
    journal.publish(u64::MAX,plan.decision_value(decision),votes).map_err(|e|e.to_string())
}

fn recover(root:&Path, plan:&Plan, journal:&mut Journal)->Result<Option<Decision>,String>{
    let Some(c)=journal.recover().map_err(|e|e.to_string())? else {return Ok(None)};
    if c.domain()!=plan.domain{return Err("wrong domain".into())}
    if c.value()==plan.decision_value(Decision::Commit){
        collect(root,plan)?;
        Ok(Some(Decision::Commit))
    } else if c.value()==plan.decision_value(Decision::Abort){
        Ok(Some(Decision::Abort))
    } else {Err("foreign decision payload".into())}
}

#[test]
fn complete_durable_prepares_before_signed_publication_and_recovery() {
    for voters in [3,5] { for participants in [3,5] {
        let temp=tempfile::tempdir().unwrap();let root=temp.path();
        let plan=Plan::new([9;16],[7;16],[8;16],parts(participants)).unwrap();
        let other=Plan::new([9;16],[7;16],[6;16],parts(participants)).unwrap();
        let (r,keys)=roster(voters);
        let cv=votes(&r,&keys,&plan,Decision::Commit);
        let av=votes(&r,&keys,&plan,Decision::Abort);
        let foreign=votes(&r,&keys,&other,Decision::Commit);
        let path=root.join("decision.db");
        let mut j=Journal::provision(&path,roster(voters).0).unwrap();
        for p in &plan.participants[..usize::from(participants)-1] {provision(root,p,&plan);}
        let last=plan.participants.last().unwrap();
        assert!(publish(root,&plan,&r,&mut j,Decision::Commit,&cv).is_err());
        assert!(!part_path(root,last).exists());
        assert_eq!(recover(root,&plan,&mut j).unwrap(),None);
        provision(root,last,&other);
        assert!(publish(root,&plan,&r,&mut j,Decision::Commit,&cv).is_err());
        // Repair fixture evidence by explicitly replacing the foreign test store.
        std::fs::remove_file(part_path(root,last)).unwrap();
        provision(root,last,&plan);
        assert!(publish(root,&plan,&r,&mut j,Decision::Commit,&foreign).is_err());
        assert_eq!(recover(root,&plan,&mut j).unwrap(),None);
        assert!(matches!(publish(root,&plan,&r,&mut j,Decision::Commit,&cv).unwrap(),Publication::New(_)));
        drop(j);
        let mut j=Journal::open(&path,roster(voters).0).unwrap();
        assert_eq!(recover(root,&plan,&mut j).unwrap(),Some(Decision::Commit));
        assert!(recover(root,&other,&mut j).is_err());
        assert!(matches!(publish(root,&plan,&r,&mut j,Decision::Commit,&cv).unwrap(),Publication::Replay(_)));
        assert_eq!(publish(root,&plan,&r,&mut j,Decision::Abort,&av).unwrap(),Publication::Conflict);
        // Retention obligation: missing proof must not become an abort or an empty slot.
        std::fs::remove_file(part_path(root,last)).unwrap();
        assert!(recover(root,&plan,&mut j).is_err());
        assert!(j.recover().unwrap().is_some());
    }}
    println!("four independent voter/participant configurations, missing/foreign prepare and certificate replay");
}

#[test]
fn signed_abort_needs_quorum_but_not_prepares() {
    let temp=tempfile::tempdir().unwrap();let root=temp.path();
    let plan=Plan::new([9;16],[7;16],[8;16],parts(5)).unwrap();
    let (r,keys)=roster(3);
    let av=votes(&r,&keys,&plan,Decision::Abort);
    let path=root.join("decision.db");
    let mut j=Journal::provision(&path,roster(3).0).unwrap();
    assert!(publish(root,&plan,&r,&mut j,Decision::Abort,&av[..1]).is_err());
    assert!(matches!(publish(root,&plan,&r,&mut j,Decision::Abort,&av).unwrap(),Publication::New(_)));
    drop(j);
    let mut j=Journal::open(&path,roster(3).0).unwrap();
    assert_eq!(recover(root,&plan,&mut j).unwrap(),Some(Decision::Abort));
    assert_eq!(plan.check_prepares(&[]),Err(BindingError::IncompletePrepare));
}
