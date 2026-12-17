//! Fixed-roster fixture interoperability test, not production Raft issuance.
//! Host verifier binds exact effect and accepts only distinct enrolled voters.
use ed25519_dalek::{Signature,Signer,SigningKey,VerifyingKey};
use sha2::{Digest,Sha256};
#[derive(Clone)]
struct Proof { id:u8, sig:[u8;64] }
fn key(id:u8)->SigningKey{SigningKey::from_bytes(&[id;32])}
fn message(resource:u8,epoch:u64,delta:i64,decision:u8,id:u8)->Vec<u8>{
 let mut b=b"atto-committed-effect-fixture-v1\0".to_vec();
 b.extend([7;16]);b.extend(Sha256::digest(b"atto-theatre-raft-settlement-test-fixture-v1"));
 b.extend([resource;16]);b.extend(epoch.to_be_bytes());b.extend(delta.to_be_bytes());b.extend([decision,id]);b
}
fn verify(resource:u8,epoch:u64,delta:i64,p:&[Proof],keys:&[VerifyingKey;5])->bool{
 if !(1..=3).contains(&resource)||epoch!=1||delta!=match resource{1=>-7,2=>7,_=>0}||!(3..=5).contains(&p.len()){return false}
 let mut seen=0u8;
 for v in p{
  if !(1..=5).contains(&v.id){return false}
  let bit=1<<(v.id-1);if seen&bit!=0{return false}seen|=bit;
  if keys[(v.id-1) as usize].verify_strict(&message(resource,epoch,delta,1,v.id),&Signature::from_bytes(&v.sig)).is_err(){return false}
 }true
}
#[test]
fn committed_effect_wire_and_quorum(){
 let keys=std::array::from_fn(|i|key(i as u8+1).verifying_key());
 let all:Vec<_>=(1..=5).map(|id|Proof{id,sig:key(id).sign(&message(1,1,-7,1,id)).to_bytes()}).collect();
 assert_eq!(message(1,1,-7,1,1).len(),115);
 assert_eq!(all[0].sig.iter().map(|b|format!("{b:02x}")).collect::<String>(),"68006438130ef21b608ea4d859988705f497e47520a09e9ba811063d490cfb1f90d1bb2e39d4d6b40416b3d47504fe008bdff254a89b021f5effafd5c2481006");
 for mask in 0u32..32{let p:Vec<_>=all.iter().enumerate().filter(|(i,_)|mask&(1<<i)!=0).map(|(_,v)|v.clone()).collect();assert_eq!(verify(1,1,-7,&p,&keys),mask.count_ones()>=3)}
 let mut p=all[..3].to_vec();
 assert!(!verify(2,1,7,&p,&keys));assert!(!verify(1,2,-7,&p,&keys));assert!(!verify(1,1,-8,&p,&keys));
 p[1]=p[0].clone();assert!(!verify(1,1,-7,&p,&keys));p[1]=all[1].clone();
 for bit in 0..512{p[1].sig[bit/8]^=1<<(bit%8);assert!(!verify(1,1,-7,&p,&keys));p[1].sig[bit/8]^=1<<(bit%8)}
 p[1].sig=key(2).sign(&message(1,1,-7,2,2)).to_bytes();assert!(!verify(1,1,-7,&p,&keys));
 p[1]=all[1].clone();assert!(verify(1,1,-7,&p,&keys));
 println!("RUST_COMMITTED_EFFECT_PROOF_PASS subsets=32 bitflips=512 wrong_decision=1 golden=1 guest_atto=0");
}

// Fixed three-record transport profile. Keep general quorum verification separate.
fn accept_frame(resource: u8, delta: i64, frame: &[u8], keys: &[VerifyingKey; 5]) -> bool {
    if frame.len() != 195 {
        return false;
    }
    let proof: Vec<_> = frame.chunks_exact(65)
        .map(|part| Proof { id: part[0], sig: part[1..].try_into().unwrap() })
        .collect();
    verify(resource, 1, delta, &proof, keys)
}

#[test]
fn raft_effect_frames() {
    let digests = [
        "3f8ac2c086d65c3e8b6b9e07e9ea3efee1964c52865eb12b87ad7f1fda3c720d",
        "06a02143214095152c72cc8bc98c6beaf511edf329aadd629b8741a17af65f43",
        "59f6920e9431d9bf89c18cdbbab89adad462a3241d4c7b1ba8b6d80b60326c93",
    ];
    let signers: [SigningKey; 5] = std::array::from_fn(|i| SigningKey::from_bytes(&[(i+1) as u8; 32]));
    let keys = std::array::from_fn(|i| signers[i].verifying_key());
    for (index, delta) in [-7, 7, 0].into_iter().enumerate() {
        let resource = (index + 1) as u8;
        let mut frame = Vec::with_capacity(195);
        for id in 3u8..=5 {
            frame.push(id);
            let msg = message(resource, 1, delta, 1, id);
            frame.extend(signers[usize::from(id - 1)].sign(&msg).to_bytes());
        }
        assert_eq!(format!("{:x}", Sha256::digest(&frame)), digests[index]);
        let accept = |b: &[u8]| accept_frame(resource, delta, b, &keys);
        assert!(accept(&frame));
        for end in 0..195 {
            assert!(!accept(&frame[..end]));
            frame[end] ^= 1;
            assert!(!accept(&frame));
            frame[end] ^= 1;
        }
        frame.push(0);
        assert!(!accept(&frame));
        frame.pop();
        assert!(accept(&frame));
        frame.copy_within(0..65, 65);
        assert!(!accept(&frame));
    }
}
