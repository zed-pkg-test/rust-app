//! Host-only composition of real durable acceptor issuance with authenticated
//! participant receipts and the bound journal. No network, Raft, or guest claim.
use signed_quorum_reference::{Roster, durable_acceptor::Acceptor, decision_journal::Publication,
    transaction_binding::{Plan,Participant,Decision,signed_prepare::{Enrollment,PrepareStore,TransactionJournal}}};
use ed25519_dalek::SigningKey;

fn key(i:u8)->SigningKey{SigningKey::from_bytes(&[i;32])}
#[test]
fn quorum_takeover_without_prior_journal_publication(){
    for n in [3u8,5] { for pcount in [3u8,5] { for chosen in [Decision::Commit,Decision::Abort] {
        let tmp=tempfile::tempdir().unwrap();let root=tmp.path();
        let parts:Vec<_>=(1..=pcount).map(|i|Participant{id:[i;16],epoch:u64::MAX-u64::from(i),intent:[i+40;32]}).collect();
        let plan=||Plan::new([7;16],[8;16],[9;16],parts.clone()).unwrap();
        let enroll=||Enrollment::new(&parts.iter().map(|p|(p.id,p.epoch,key(p.id[0]+20).verifying_key().to_bytes())).collect::<Vec<_>>()).unwrap();
        let roster=||Roster::new([7;16],&(1..=n).map(|i|([i;16],key(i).verifying_key().to_bytes())).collect::<Vec<_>>()).unwrap();
        let mut receipts=Vec::new();
        if chosen==Decision::Commit{
            for p in &parts{
                let mut store=PrepareStore::provision(&root.join(format!("p{}",p.id[0])),p.id,p.epoch,key(p.id[0]+20)).unwrap();
                receipts.push(store.prepare(&plan()).unwrap());
            }
        }
        for i in 1..=n {Acceptor::provision(&root.join(format!("v{i}")),roster(),[i;16],key(i)).unwrap();}
        let open=|i|Acceptor::open(&root.join(format!("v{i}")),roster(),[i;16],key(i)).unwrap();
        let q=n/2+1;let v=plan().decision_value(chosen);
        let opposite=if chosen==Decision::Commit{Decision::Abort}else{Decision::Commit};
        let bad_value=plan().decision_value(opposite);
        let first:Vec<_>=(1..=q).map(|i|open(i).prepare(1).unwrap()).collect();
        let first_votes:Vec<_>=(1..=q).map(|i|open(i).accept(1,v,&first).unwrap()).collect();
        let path=root.join("journal");let mut j=TransactionJournal::provision(&path,roster(),plan(),enroll()).unwrap();
        assert_eq!(j.recover().unwrap(),None);
        assert!(j.publish(1,chosen,&receipts,&first_votes[..usize::from(q-1)]).is_err());
        drop(j);
        // Coordinator loses its volatile certificate; only persistent voter state remains.
        drop(first_votes);drop(first);
        let high=u64::MAX;let later:Vec<_>=(q..=n).map(|i|open(i).prepare(high).unwrap()).collect();
        assert_eq!(roster().select(high,&later,bad_value).unwrap(),v);
        assert!(open(q).accept(high,bad_value,&later).is_err());
        assert!(open(q).prepare(1).is_err());
        let votes:Vec<_>=(q..=n).map(|i|open(i).accept(high,v,&later).unwrap()).collect();
        let mut j=TransactionJournal::open(&path,roster(),plan(),enroll()).unwrap();
        assert_eq!(j.recover().unwrap(),None);
        if chosen==Decision::Commit {
            assert!(j.publish(high,chosen,&receipts[..receipts.len()-1],&votes).is_err());
            let mut forged=receipts.clone();forged[0].signature[0]^=1;
            assert!(j.publish(high,chosen,&forged,&votes).is_err());
        }
        assert!(j.publish(high,opposite,&[],&votes).is_err());
        assert_eq!(j.recover().unwrap(),None);
        assert!(matches!(j.publish(high,chosen,&receipts,&votes).unwrap(),Publication::New(_)));
        drop(j);
        let mut j=TransactionJournal::open(&path,roster(),plan(),enroll()).unwrap();
        assert_eq!(j.recover().unwrap(),Some(chosen));
        assert!(matches!(j.publish(high,chosen,&receipts,&votes).unwrap(),Publication::Replay(_)));
    }}}
    println!("THEATRE_ACCEPTOR_JOURNAL_PASS configurations=8 guest_atto=0");
}
