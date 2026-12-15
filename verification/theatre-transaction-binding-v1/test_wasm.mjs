import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
const mod=new WebAssembly.Module(readFileSync(process.argv[2]));
assert.deepEqual(WebAssembly.Module.imports(mod),[]);
const e=new WebAssembly.Instance(mod).exports;
const at=(ptr,len)=>Buffer.from(e.memory.buffer,ptr,len);
const input=at(e.tx_input(),48+32*56), evidence=at(e.tx_evidence(),32+32*88), output=at(e.tx_output(),16+48+1+32*56);
const sha=b=>createHash('sha256').update(b).digest();
const id=i=>Buffer.alloc(16,i);
const part=i=>{const b=Buffer.alloc(56);id(i).copy(b);b.writeBigUInt64BE(i===1?1n:i===2?9007199254740993n:18446744073709551615n,16);b.fill(i+10,24);return b};
const parts=n=>Array.from({length:n},(_,i)=>part(i+1));
const scope=(d=1,t=2,x=3)=>Buffer.concat([id(d),id(t),id(x)]);
function load(ps,s=scope()){input.fill(0);s.copy(input);ps.forEach((p,i)=>p.copy(input,48+i*56))}
function digest(ps,s=scope()){
  load(ps,s);const n=e.tx_plan(ps.length);assert.equal(n,65+ps.length*56);
  const canonical=Buffer.concat([Buffer.from('atto-tx-plan-v1\0'),s,Buffer.from([ps.length]),...ps.slice().sort((a,b)=>Buffer.compare(a.subarray(0,16),b.subarray(0,16)))]);
  assert.deepEqual(output.subarray(0,n),canonical);return sha(canonical);
}
function receipts(h,rs){evidence.fill(0);h.copy(evidence);rs.forEach((r,i)=>r.copy(evidence,32+i*88))}
function* permutations(a,i=0){if(i===a.length){yield a.slice();return}for(let j=i;j<a.length;j++){[a[i],a[j]]=[a[j],a[i]];yield* permutations(a,i+1);[a[i],a[j]]=[a[j],a[i]]}}
const gold=digest(parts(3));assert.equal(gold.toString('hex'),'a9dc0d8a7463981817c6c1a8a82dd9c0f3640c02d3ab33fe6aa8c83f6534ecb2');
receipts(gold,[]);
for(const [v,h] of [[1,'6be96314ee73f01db5dab9a80ce3e01fda51d1866e7591f4a07eb530a3adfd1d'],[2,'99ba34bb2057b86135ec71e402405495134979933f0ff6628e53b914c358fca2']]){
  const len=e.tx_decision(v);const b=Buffer.concat([Buffer.from('atto-tx-decision-v1\0'),gold,Buffer.from([v])]);
  assert.deepEqual(output.subarray(0,len),b);assert.equal(sha(b).toString('hex'),h);
}
assert.equal(e.tx_decision(0),0);assert.equal(e.tx_decision(3),0);
let subsets=0,perms=0;
for(const n of [3,5]){
  const ps=parts(n),h=digest(ps),foreign=digest(ps,scope(1,2,4));
  assert.notDeepEqual(h,foreign);
  for(const p of permutations(ps.slice())){assert.deepEqual(digest(p),h);perms++}
  load(ps);
  const rs=ps.map(p=>Buffer.concat([h,p]));
  for(let m=0;m<1<<n;m++){const sub=rs.filter((_,i)=>m&(1<<i));receipts(h,sub);assert.equal(e.tx_complete(n,sub.length),Number(m===(1<<n)-1));subsets++}
  const bad=rs.map(v=>Buffer.from(v));foreign.copy(bad[0]);receipts(h,bad);assert.equal(e.tx_complete(n,n),0);
  receipts(h,[rs[0],rs[0],...rs.slice(2)]);assert.equal(e.tx_complete(n,n),0);
  for(const index of [32+23,32+24]){const bad=rs.map(v=>Buffer.from(v));bad[1][index]^=1;receipts(h,bad);assert.equal(e.tx_complete(n,n),0)}
  receipts(h,rs.slice().reverse());assert.equal(e.tx_complete(n,n),1);
}
assert.notDeepEqual(digest(parts(3),scope(4,2,3)),gold);assert.notDeepEqual(digest(parts(3),scope(1,4,3)),gold);
load(parts(3));assert.equal(e.tx_plan(0),0);assert.equal(e.tx_plan(33),0);assert.equal(e.tx_plan(-1),0);assert.equal(e.tx_complete(33,33),0);
load(parts(3),scope(0,2,3));assert.equal(e.tx_plan(3),0);
load(parts(3));input.fill(0,48+16,48+24);assert.equal(e.tx_plan(3),0);
load([part(1),part(1),part(3)]);assert.equal(e.tx_plan(3),0);
const full=parts(32),fullDigest=digest(full);receipts(fullDigest,full.map(p=>Buffer.concat([fullDigest,p])));assert.equal(e.tx_complete(32,32),1);
assert.equal(subsets,40);assert.equal(perms,126);
console.log('WASM_TX_WIRE_PASS subsets=40 permutations=126 imports=0 guest_atto=0 host_sha256=1');
