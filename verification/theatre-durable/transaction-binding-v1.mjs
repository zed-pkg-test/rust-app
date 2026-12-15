// Candidate fixed transaction identity: host-only, not a consensus verifier.
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const MAX=(1n<<64n)-1n;
const id=b=>Buffer.isBuffer(b)&&b.length===16&&b.some(x=>x!==0);
const hash=chunks=>createHash('sha256').update(Buffer.concat(chunks)).digest();
function canonical(parts){
  if(!Array.isArray(parts)||parts.length<1||parts.length>32)throw Error('participant count');
  const copy=parts.map(p=>{
    if(!id(p.id)||typeof p.epoch!=='bigint'||p.epoch<1n||p.epoch>MAX||!Buffer.isBuffer(p.intent)||p.intent.length!==32)throw Error('participant');
    return {id:Buffer.from(p.id),epoch:p.epoch,intent:Buffer.from(p.intent)};
  }).sort((a,b)=>Buffer.compare(a.id,b.id));
  if(copy.some((p,i)=>i>0&&p.id.equals(copy[i-1].id)))throw Error('duplicate');
  return copy;
}
export function plan(domain,tenant,tx,parts){
  if(![domain,tenant,tx].every(id))throw Error('scope');
  const ordered=canonical(parts),chunks=[Buffer.from('atto-tx-plan-v1\0','ascii'),domain,tenant,tx,Buffer.of(ordered.length)];
  for(const p of ordered){const epoch=Buffer.alloc(8);epoch.writeBigUInt64BE(p.epoch);chunks.push(p.id,epoch,p.intent);}
  return hash(chunks);
}
export function decision(digest,commit){
  if(!Buffer.isBuffer(digest)||digest.length!==32||typeof commit!=='boolean')throw Error('decision');
  return hash([Buffer.from('atto-tx-decision-v1\0','ascii'),digest,Buffer.of(commit?1:2)]);
}
const receipts=(digest,parts)=>parts.map(participant=>({planDigest:Buffer.from(digest),participant}));
export function complete(digest,expected,trusted){
  if(!Array.isArray(trusted)||!Array.isArray(expected)||expected.length!==trusted.length)return false;
  try{
    if(!Buffer.isBuffer(digest)||digest.length!==32||trusted.some(r=>!r||!Buffer.isBuffer(r.planDigest)||!r.planDigest.equals(digest)))return false;
    const a=canonical(expected),b=canonical(trusted.map(r=>r.participant));
    return a.every((p,i)=>p.id.equals(b[i].id)&&p.epoch===b[i].epoch&&p.intent.equals(b[i].intent));
  }catch{return false;}
}
const parts=[[1,1n],[2,(1n<<53n)+1n],[3,MAX]].map(([i,epoch])=>({id:Buffer.alloc(16,i),epoch,intent:Buffer.alloc(32,i+10)}));
const d=Buffer.alloc(16,1),t=Buffer.alloc(16,2),x=Buffer.alloc(16,3),h=plan(d,t,x,parts);
assert.equal(h.toString('hex'),'a9dc0d8a7463981817c6c1a8a82dd9c0f3640c02d3ab33fe6aa8c83f6534ecb2');
assert.equal(decision(h,true).toString('hex'),'6be96314ee73f01db5dab9a80ce3e01fda51d1866e7591f4a07eb530a3adfd1d');
assert.equal(decision(h,false).toString('hex'),'99ba34bb2057b86135ec71e402405495134979933f0ff6628e53b914c358fca2');
for(let mask=0;mask<8;mask++)assert.equal(complete(h,parts,receipts(h,parts.filter((_,i)=>mask&(1<<i)))),mask===7);
assert.deepEqual(plan(d,t,x,parts.slice().reverse()),h);
for(const tuple of [[Buffer.alloc(16,4),t,x],[d,Buffer.alloc(16,4),x],[d,t,Buffer.alloc(16,4)]])assert.notDeepEqual(plan(...tuple,parts),h);
assert.equal(complete(h,parts,receipts(h,[parts[0],parts[0],parts[2]])),false);
assert.equal(complete(h,parts,receipts(h,[parts[0],{...parts[1],epoch:1n<<53n},parts[2]])),false);
assert.equal(complete(h,parts,receipts(plan(d,t,Buffer.alloc(16,4),parts),parts)),false);
for(const epoch of [0n,-1n,MAX+1n,Number.MAX_SAFE_INTEGER])assert.throws(()=>plan(d,t,x,[{...parts[0],epoch}]));
assert.throws(()=>plan(d,t,x,[]));assert.throws(()=>plan(d,t,x,[parts[0],parts[0]]));
assert.throws(()=>decision(h,1));
console.log('THEATRE_TX_BINDING_HOST_PASS '+h.toString('hex')+' prepare_subsets=8 guest_atto=0');
