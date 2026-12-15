//! Host-only independent wire and complete prepare witness; not Cranelift guest lowering.
use sha2::{Digest as _, Sha256};
type Id = [u8; 16];
type Hash = [u8; 32];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part { id: Id, epoch: u64, intent: Hash }
#[derive(Clone, Copy)]
struct Receipt { plan: Hash, part: Part }
struct Plan { digest: Hash, parts: Vec<Part> }
fn ordered(mut p: Vec<Part>) -> Option<Vec<Part>> {
    if !(1..=32).contains(&p.len()) { return None; }
    p.sort_unstable_by_key(|v| v.id);
    if p.iter().any(|v| v.id == [0;16] || v.epoch == 0) || p.windows(2).any(|v|v[0].id==v[1].id) { return None; }
    Some(p)
}
fn make(d: Id, t: Id, x: Id, parts: Vec<Part>) -> Option<Plan> {
    if [d,t,x].contains(&[0;16]) { return None; }
    let parts=ordered(parts)?;
    let mut b=b"atto-tx-plan-v1\0".to_vec();
    b.extend(d); b.extend(t); b.extend(x); b.push(parts.len() as u8);
    for p in &parts { b.extend(p.id); b.extend(p.epoch.to_be_bytes()); b.extend(p.intent); }
    Some(Plan { digest: Sha256::digest(&b).into(), parts })
}
fn decision(p:&Plan, outcome:u8)->Option<Hash>{
    if ![1,2].contains(&outcome){return None;}
    let mut b=b"atto-tx-decision-v1\0".to_vec();b.extend(p.digest);b.push(outcome);
    Some(Sha256::digest(b).into())
}
fn complete(p:&Plan,r:&[Receipt])->bool{
    if r.len()!=p.parts.len()||r.iter().any(|v|v.plan!=p.digest){return false;}
    ordered(r.iter().map(|v|v.part).collect()).is_some_and(|v|v==p.parts)
}
fn parts(n:u8)->Vec<Part>{(1..=n).map(|i|Part{id:[i;16],epoch:match i{1=>1,2=>9007199254740993,_=>u64::MAX},intent:[i+10;32]}).collect()}
fn hex(x:Hash)->String{x.iter().map(|v|format!("{v:02x}")).collect()}
fn permute(p:&mut [Part],start:usize,f:&mut impl FnMut(&[Part])){
    if start==p.len(){f(p);return;}
    for i in start..p.len(){p.swap(start,i);permute(p,start+1,f);p.swap(start,i);}
}
#[test]
fn goldens_scope_and_bounds(){
    let p=make([1;16],[2;16],[3;16],parts(3)).unwrap();
    assert_eq!(hex(p.digest),"a9dc0d8a7463981817c6c1a8a82dd9c0f3640c02d3ab33fe6aa8c83f6534ecb2");
    assert_eq!(hex(decision(&p,1).unwrap()),"6be96314ee73f01db5dab9a80ce3e01fda51d1866e7591f4a07eb530a3adfd1d");
    assert_eq!(hex(decision(&p,2).unwrap()),"99ba34bb2057b86135ec71e402405495134979933f0ff6628e53b914c358fca2");
    assert!(decision(&p,0).is_none()&&decision(&p,3).is_none());
    for (d,t,x) in [([4;16],[2;16],[3;16]),([1;16],[4;16],[3;16]),([1;16],[2;16],[4;16])] { assert_ne!(p.digest,make(d,t,x,parts(3)).unwrap().digest); }
    for (d,t,x) in [([0;16],[2;16],[3;16]),([1;16],[0;16],[3;16]),([1;16],[2;16],[0;16])] { assert!(make(d,t,x,parts(3)).is_none()); }
    assert!(make([1;16],[2;16],[3;16],vec![]).is_none());
    assert!(make([1;16],[2;16],[3;16],parts(33)).is_none());
    assert!(make([1;16],[2;16],[3;16],parts(32)).is_some());
    let mut p=parts(3);p[1].id=p[0].id;assert!(make([1;16],[2;16],[3;16],p).is_none());
    let mut p=parts(3);p[0].epoch=0;assert!(make([1;16],[2;16],[3;16],p).is_none());
}
#[test]
fn full_preparation_permutations_and_substitution(){
    let mut subsets=0;let mut permutations=0;
    for n in [3,5]{
        let p=make([1;16],[2;16],[3;16],parts(n)).unwrap();
        permute(&mut parts(n),0,&mut |v|{assert_eq!(make([1;16],[2;16],[3;16],v.to_vec()).unwrap().digest,p.digest);permutations+=1;});
        let r:Vec<_>=p.parts.iter().map(|part|Receipt{plan:p.digest,part:*part}).collect();
        for mask in 0..1usize<<n {
            let sub:Vec<_>=r.iter().enumerate().filter(|(i,_)|mask&(1<<i)!=0).map(|(_,v)|*v).collect();
            assert_eq!(complete(&p,&sub),mask==(1<<n)-1);subsets+=1;
        }
        let mut bad=r.clone();bad[0].plan=make([1;16],[2;16],[4;16],parts(n)).unwrap().digest;assert!(!complete(&p,&bad));
        let mut bad=r.clone();bad[1]=bad[0];assert!(!complete(&p,&bad));
        let mut bad=r.clone();bad[1].part.epoch-=1;assert!(!complete(&p,&bad));
        let mut bad=r.clone();bad[1].part.intent[0]^=1;assert!(!complete(&p,&bad));
        let mut reverse=r;reverse.reverse();assert!(complete(&p,&reverse));
    }
    assert_eq!((subsets,permutations),(40,126));
    println!("CRANELIFT_TX_HOST_PASS subsets={subsets} permutations={permutations} guest_atto=0");
}

#[cfg(test)]
mod signed_prepare;

#[cfg(test)]
mod voter;
