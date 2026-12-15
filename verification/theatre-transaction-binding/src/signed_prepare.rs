//! Independent Rust host witness for Cranelift; not guest lowering.
use super::*;
use ed25519_dalek::{Signature,Signer,SigningKey,VerifyingKey};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Clone,Copy)]
struct Signed { e:Receipt, signature:[u8;64] }
fn message(e:&Receipt)->Vec<u8>{
    let mut b=b"atto-tx-prepare-receipt-v1\0".to_vec();
    b.extend(e.plan);b.extend(e.part.id);b.extend(e.part.epoch.to_be_bytes());b.extend(e.part.intent);b
}
fn enroll(entries:&[(Id,u64,[u8;32])])->Option<BTreeMap<(Id,u64),VerifyingKey>>{
    if !(1..=32).contains(&entries.len()){return None}
    let mut out=BTreeMap::new();let mut ids=BTreeSet::new();let mut keys=BTreeSet::new();
    for (id,epoch,bytes) in entries{
        let k=VerifyingKey::from_bytes(bytes).ok()?;
        if *id==[0;16]||*epoch==0||k.is_weak()||!ids.insert(*id)||!keys.insert(*bytes){return None}
        out.insert((*id,*epoch),k);
    }
    Some(out)
}
fn admit(p:&Plan,r:&[Signed],keys:&BTreeMap<(Id,u64),VerifyingKey>)->bool{
    if keys.len()!=p.parts.len()||r.len()!=p.parts.len(){return false}
    let evidence:Vec<_>=r.iter().map(|r|r.e).collect();
    complete(p,&evidence)&&r.iter().all(|r|keys.get(&(r.e.part.id,r.e.part.epoch)).is_some_and(|k|k.verify_strict(&message(&r.e),&Signature::from_bytes(&r.signature)).is_ok()))
}
#[test]
fn shared_signatures_and_all_prepare_sets(){
    let p=make([1;16],[2;16],[3;16],parts(3)).unwrap();
    let keys:Vec<_>=(1..=3).map(|i|SigningKey::from_bytes(&[i;32])).collect();
    let entries:Vec<_>=p.parts.iter().zip(&keys).map(|(p,k)|(p.id,p.epoch,k.verifying_key().to_bytes())).collect();
    let enrollment=enroll(&entries).unwrap();
    let rs:Vec<_>=p.parts.iter().zip(&keys).map(|(part,k)|{let e=Receipt{plan:p.digest,part:*part};Signed{e,signature:k.sign(&message(&e)).to_bytes()}}).collect();
    let gold=["7753074777750a67751bd2d8a70e20a3bf19a2ea2f8147e10387ffadc89952e1f7cdca373142445573a883b0e5093b15f583dbeb5899bfbf19383d5fc3d9fc05","21d98602258ccc8f3c9b3ce16767d4f36bdf3473d5b233c69c4982b81cf44d5ad6df7adefdd48b87eea90ca9ea6daaccf280875d8e551d8eba84c52c60f8810d","a94184fcb3cda40355d35d8aab1c8f1d0b4d3a7afe2e460fcd7f2abbbb3c68ed52fbe8cc352d0258bd28746201651f68a987a1d9e3a60c0acac9dd306bf98e04"];
    for (r,g) in rs.iter().zip(gold){assert_eq!(r.signature.iter().map(|v|format!("{v:02x}")).collect::<String>(),g);}
    for mask in 0..8{let selected:Vec<_>=rs.iter().enumerate().filter(|(i,_)|mask&(1<<i)!=0).map(|(_,r)|*r).collect();assert_eq!(admit(&p,&selected,&enrollment),mask==7);}
    let mut rev=rs.clone();rev.reverse();assert!(admit(&p,&rev,&enrollment));
    for bit in 0..512{let mut bad=rs.clone();bad[1].signature[bit/8]^=1<<(bit%8);assert!(!admit(&p,&bad,&enrollment));}
    let mut bad=rs.clone();bad[1]=bad[0];assert!(!admit(&p,&bad,&enrollment));
    let foreign=make([1;16],[2;16],[4;16],parts(3)).unwrap();let mut bad=rs.clone();for r in &mut bad{r.e.plan=foreign.digest;}assert!(!admit(&foreign,&bad,&enrollment));
    let mut bad=rs.clone();bad[1].signature=keys[0].sign(&message(&bad[1].e)).to_bytes();assert!(!admit(&p,&bad,&enrollment));
    let mut newer=entries.clone();newer[1].1+=1;assert!(!admit(&p,&rs,&enroll(&newer).unwrap()));
    let mut duplicate=entries.clone();duplicate[1].2=duplicate[0].2;assert!(enroll(&duplicate).is_none());
    assert!(!admit(&p,&rs,&enroll(&entries[..2]).unwrap()));
    println!("CRANELIFT_SIGNED_PREPARE_PASS goldens=3 subsets=8 bitflips=512 guest_atto=0");
}
