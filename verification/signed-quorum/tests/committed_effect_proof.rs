//! Fixed public fixture enrollment; host-only, not production Raft issuance.
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

fn delta_for(resource: u8) -> i64 {
    match resource { 1 => -7, 2 => 7, _ => 0 }
}
fn message(resource: u8, epoch: u64, delta: i64, decision: u8, id: u8) -> Vec<u8> {
    let mut b = b"atto-committed-effect-fixture-v1\0".to_vec();
    b.extend_from_slice(&[7; 16]);
    b.extend_from_slice(&Sha256::digest(b"atto-theatre-raft-settlement-test-fixture-v1"));
    b.extend_from_slice(&[resource; 16]);
    b.extend_from_slice(&epoch.to_be_bytes());
    b.extend_from_slice(&delta.to_be_bytes());
    b.extend_from_slice(&[decision, id]);
    b
}
fn verify_effect(resource: u8, epoch: u64, delta: i64, proof: &[(u8, Vec<u8>)], keys: &[VerifyingKey; 5]) -> bool {
    if !(1..=3).contains(&resource) || epoch != 1 || delta != delta_for(resource) || !(3..=5).contains(&proof.len()) {
        return false;
    }
    let mut seen = 0u8;
    for (id, bytes) in proof {
        if !(1..=5).contains(id) { return false; }
        let bit = 1u8 << (*id - 1);
        if seen & bit != 0 { return false; }
        seen |= bit;
        let Ok(sig) = Signature::from_slice(bytes) else { return false; };
        if keys[usize::from(*id - 1)].verify_strict(&message(resource, epoch, delta, 1, *id), &sig).is_err() {
            return false;
        }
    }
    true
}
#[test]
fn committed_effect_fixture_parity() {
    let keys: [SigningKey; 5] = std::array::from_fn(|i| SigningKey::from_bytes(&[(i+1) as u8;32]));
    let pubs = std::array::from_fn(|i| keys[i].verifying_key());
    for resource in 1..=3 {
        let delta = delta_for(resource);
        let all: Vec<_> = keys.iter().enumerate().map(|(i,k)| {
            let id = (i+1) as u8;
            (id, k.sign(&message(resource,1,delta,1,id)).to_bytes().to_vec())
        }).collect();
        assert_eq!(message(resource,1,delta,1,1).len(),115);
        if resource == 1 {
            let hex: String = all[0].1.iter().map(|b|format!("{b:02x}")).collect();
            assert_eq!(hex,"68006438130ef21b608ea4d859988705f497e47520a09e9ba811063d490cfb1f90d1bb2e39d4d6b40416b3d47504fe008bdff254a89b021f5effafd5c2481006");
        }
        for mask in 0u8..32 {
            let proof: Vec<_> = all.iter().enumerate().filter(|(i,_)| mask & (1u8<<i) != 0).map(|(_,p)|p.clone()).collect();
            assert_eq!(verify_effect(resource,1,delta,&proof,&pubs),proof.len()>=3);
        }
        let p = all[..3].to_vec();
        assert!(verify_effect(resource,1,delta,&p,&pubs));
        assert!(!verify_effect(resource,2,delta,&p,&pubs));
        assert!(!verify_effect(resource,1,delta+1,&p,&pubs));
        let other=if resource==1 {2} else {1};
        assert!(!verify_effect(other,1,delta_for(other),&p,&pubs));
        assert!(!verify_effect(resource,1,delta,&[p[0].clone(),p[0].clone(),p[2].clone()],&pubs));
        for bit in 0..512 {
            let mut bad=p.clone();bad[1].1[bit/8]^=1u8<<(bit%8);
            assert!(!verify_effect(resource,1,delta,&bad,&pubs));
        }
        let mut wrong_decision=p.clone();
        wrong_decision[1].1=keys[1].sign(&message(resource,1,delta,2,2)).to_bytes().to_vec();
        assert!(!verify_effect(resource,1,delta,&wrong_decision,&pubs));
        for id in [0,6] {
            let mut bad=p.clone();bad[0].0=id;
            assert!(!verify_effect(resource,1,delta,&bad,&pubs));
        }
        for len in [63,65] {
            let mut bad=p.clone();bad[0].1.resize(len,0);
            assert!(!verify_effect(resource,1,delta,&bad,&pubs));
        }
    }
    println!("RUST_COMMITTED_EFFECT_PROOF_PASS resources=3 subsets=96 bitflips=1536 golden=1 guest_atto=0");
}

// Fixed three-record transport profile. Keep general quorum verification separate.
fn accept_frame(resource: u8, delta: i64, frame: &[u8], keys: &[VerifyingKey; 5]) -> bool {
    if frame.len() != 195 {
        return false;
    }
    let proof: Vec<_> = frame.chunks_exact(65)
        .map(|part| (part[0], part[1..].to_vec()))
        .collect();
    verify_effect(resource, 1, delta, &proof, keys)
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
