// Fixed public test enrollment, not a production Raft certificate issuer.
import assert from 'node:assert/strict';
import {createHash,createPrivateKey,createPublicKey,sign,verify} from 'node:crypto';
const scope=createHash('sha256').update('atto-theatre-raft-settlement-test-fixture-v1').digest();
const keys=Array.from({length:5},(_,j)=>createPrivateKey({key:Buffer.concat([Buffer.from('302e020100300506032b657004220420','hex'),Buffer.alloc(32,j+1)]),type:'pkcs8',format:'der'}));
const pubs=keys.map(k=>createPublicKey(k));
const deltaFor=r=>r===1?-7n:r===2?7n:0n;
function msg(resource,epoch,delta,id,decision=1){
 const b=Buffer.alloc(16);b.writeBigUInt64BE(epoch);b.writeBigInt64BE(delta,8);
 return Buffer.concat([Buffer.from('atto-committed-effect-fixture-v1\0'),Buffer.alloc(16,7),scope,Buffer.alloc(16,resource),b,Buffer.of(decision,id)]);
}
export function verifyEffect(resource,epoch,delta,proof){
 if(!Number.isInteger(resource)||resource<1||resource>3||epoch!==1n||delta!==deltaFor(resource)||!Array.isArray(proof)||proof.length<3||proof.length>5)return false;
 let seen=0;
 for(const p of proof){
  if(!p||!Number.isInteger(p.id)||p.id<1||p.id>5||!Buffer.isBuffer(p.sig)||p.sig.length!==64)return false;
  const bit=1<<(p.id-1);if(seen&bit)return false;seen|=bit;
  if(!verify(null,msg(resource,epoch,delta,p.id),pubs[p.id-1],p.sig))return false;
 }
 return true;
}
// The Raft fixture transports exactly three records from voters 3, 4, 5.
// The general quorum verifier still accepts other valid voter subsets.
function acceptFrame(resource, delta, frame) {
 if (!Buffer.isBuffer(frame) || frame.length !== 195) return false;
 const proof = [];
 for (let off = 0; off < frame.length; off += 65) {
  proof.push({id: frame[off], sig: frame.subarray(off + 1, off + 65)});
 }
 return verifyEffect(resource, 1n, delta, proof);
}

const raftDigests = [
 '3f8ac2c086d65c3e8b6b9e07e9ea3efee1964c52865eb12b87ad7f1fda3c720d',
 '06a02143214095152c72cc8bc98c6beaf511edf329aadd629b8741a17af65f43',
 '59f6920e9431d9bf89c18cdbbab89adad462a3241d4c7b1ba8b6d80b60326c93'
];
for(let resource=1;resource<=3;resource++){
 const delta=deltaFor(resource),all=keys.map((k,j)=>({id:j+1,sig:sign(null,msg(resource,1n,delta,j+1),k)}));
 assert.equal(msg(resource,1n,delta,1).length,115);
 
 const frame = Buffer.concat(all.slice(2).flatMap(v => [Buffer.of(v.id), v.sig]));
 assert.equal(createHash('sha256').update(frame).digest('hex'), raftDigests[resource-1]);
 assert(acceptFrame(resource, delta, frame));
 for (let n = 0; n < frame.length; n++) assert(!acceptFrame(resource, delta, frame.subarray(0, n)));
 assert(!acceptFrame(resource, delta, Buffer.concat([frame, Buffer.of(0)])));
 for (let offset = 0; offset < frame.length; offset++) {
  const changed = Buffer.from(frame);
  changed[offset] ^= 1;
  assert(!acceptFrame(resource, delta, changed));
 }
 assert(!acceptFrame(resource, delta, Buffer.concat([frame.subarray(0,65),frame.subarray(0,130)])));
 assert(acceptFrame(resource, delta, frame));
 if(resource===1)assert.equal(all[0].sig.toString('hex'),'68006438130ef21b608ea4d859988705f497e47520a09e9ba811063d490cfb1f90d1bb2e39d4d6b40416b3d47504fe008bdff254a89b021f5effafd5c2481006');
 for(let mask=0;mask<32;mask++){const p=all.filter((_,i)=>mask&(1<<i));assert.equal(verifyEffect(resource,1n,delta,p),p.length>=3)}
 const p=all.slice(0,3);assert(verifyEffect(resource,1n,delta,p.slice().reverse()));
 assert(!verifyEffect(resource,2n,delta,p));assert(!verifyEffect(resource,1n,delta+1n,p));
 const other=resource===1?2:1;assert(!verifyEffect(other,1n,deltaFor(other),p));
 assert(!verifyEffect(resource,1n,delta,[p[0],p[0],p[2]]));
 for(let bit=0;bit<512;bit++){
  const sig=Buffer.from(p[1].sig);sig[bit>>3]^=1<<(bit&7);
  assert(!verifyEffect(resource,1n,delta,[p[0],{id:2,sig},p[2]]));
 }
 for(const bad of [null,[],[null,...p.slice(1)],[{id:0,sig:p[0].sig},...p.slice(1)],[{id:6,sig:p[0].sig},...p.slice(1)],[{id:1,sig:Buffer.alloc(63)},...p.slice(1)],[{id:1,sig:Buffer.alloc(65)},...p.slice(1)],[...all,p[0]]])assert(!verifyEffect(resource,1n,delta,bad));
 assert(!verifyEffect(resource,1n,delta,[p[0],{id:2,sig:sign(null,msg(resource,1n,delta,2,2),keys[1])},p[2]]));
 assert(!verifyEffect(resource,1,delta,p));assert(!verifyEffect(resource,1n,Number(delta),p));
}
console.log('JS_COMMITTED_EFFECT_PROOF_PASS resources=3 subsets=96 bitflips=1536 malformed=24 golden=1 guest_atto=0');
