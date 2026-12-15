// Trusted synchronous host adapter. Never expose this instance or its memory
// to an untrusted guest; signatures and canonical hashing happen on the host.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createHash,createPublicKey,verify} from 'node:crypto';
const mod=new WebAssembly.Module(readFileSync(process.argv[2]));
assert.deepEqual(WebAssembly.Module.imports(mod),[]);
const e=new WebAssembly.Instance(mod).exports;
const at=(p,n)=>Buffer.from(e.memory.buffer,p,n);
const input=at(e.tx_input(),48+32*56),ev=at(e.tx_evidence(),32+32*88),out=at(e.tx_output(),16+48+1+32*56);
const id=i=>Buffer.alloc(16,i);
const parts=[1,2,3].map(i=>{let b=Buffer.alloc(56);id(i).copy(b);b.writeBigUInt64BE(i===1?1n:i===2?9007199254740993n:18446744073709551615n,16);b.fill(i+10,24);return b});
const scope=x=>Buffer.concat([id(1),id(2),id(x)]);
const sha=b=>createHash('sha256').update(b).digest();
function load(s,ps){input.fill(0);out.fill(0);if(!Buffer.isBuffer(s)||s.length!==48||!Array.isArray(ps)||ps.length<1||ps.length>32||ps.some(p=>!Buffer.isBuffer(p)||p.length!==56))return null;s.copy(input);ps.forEach((p,i)=>p.copy(input,48+i*56));let n=e.tx_plan(ps.length);return n?sha(out.subarray(0,n)):null}
const h=load(scope(3),parts);
assert.equal(h.toString('hex'),'a9dc0d8a7463981817c6c1a8a82dd9c0f3640c02d3ab33fe6aa8c83f6534ecb2');
const pubs=['8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c','8139770ea87d175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8fc9b394','ed4928c628d1c2c6eae90338905995612959273a5c63f93636c14614ac8737d1'];
const sigs=['7753074777750a67751bd2d8a70e20a3bf19a2ea2f8147e10387ffadc89952e1f7cdca373142445573a883b0e5093b15f583dbeb5899bfbf19383d5fc3d9fc05','21d98602258ccc8f3c9b3ce16767d4f36bdf3473d5b233c69c4982b81cf44d5ad6df7adefdd48b87eea90ca9ea6daaccf280875d8e551d8eba84c52c60f8810d','a94184fcb3cda40355d35d8aab1c8f1d0b4d3a7afe2e460fcd7f2abbbb3c68ed52fbe8cc352d0258bd28746201651f68a987a1d9e3a60c0acac9dd306bf98e04'];
const keys=new Map(parts.map((p,i)=>[p.subarray(0,24).toString('hex'),createPublicKey({key:Buffer.concat([Buffer.from('302a300506032b6570032100','hex'),Buffer.from(pubs[i],'hex')]),format:'der',type:'spki'})]));
const rs=parts.map((p,i)=>({record:Buffer.concat([h,p]),sig:Buffer.from(sigs[i],'hex')}));
function admit(s,ps,receipts,enrollment=keys){
  // Bounded immutable snapshots; no callback or await between verification and gate.
  input.fill(0);ev.fill(0);out.fill(0);
  if(!Buffer.isBuffer(s)||s.length!==48||!Array.isArray(ps)||ps.length<1||ps.length>32||
     !Array.isArray(receipts)||receipts.length!==ps.length||!(enrollment instanceof Map)||
     ps.some(b=>!Buffer.isBuffer(b)||b.length!==56)||
     receipts.some(x=>!x||!Buffer.isBuffer(x.record)||x.record.length!==88||!Buffer.isBuffer(x.sig)||x.sig.length!==64))return false;
  const p=ps.map(b=>Buffer.from(b)),r=receipts.map(x=>({record:Buffer.from(x.record),sig:Buffer.from(x.sig)}));
  if(p.some(b=>b.length!==56)||r.some(x=>x.record.length!==88||x.sig.length!==64))return false;
  if(enrollment.size!==p.length||p.some(b=>!enrollment.has(b.subarray(0,24).toString('hex'))))return false;
  if([...enrollment.values()].some(k=>!k||k.type!=='public'||k.asymmetricKeyType!=='ed25519'))return false;
  const encoded=new Set([...enrollment.values()].map(k=>k.export({type:'spki',format:'der'}).toString('hex')));
  if(encoded.size!==enrollment.size)return false;
  const digest=load(Buffer.from(s),p);if(!digest)return false;
  ev.fill(0);digest.copy(ev);
  for(let i=0;i<r.length;i++){
    const {record,sig}=r[i],key=enrollment.get(record.subarray(32,56).toString('hex'));
    if(!key||!record.subarray(0,32).equals(digest)||!verify(null,Buffer.concat([Buffer.from('atto-tx-prepare-receipt-v1\0'),record]),key,sig))return false;
    record.copy(ev,32+i*88);
  }
  return e.tx_complete(p.length,r.length)===1;
}
for(let m=0;m<8;m++)assert.equal(admit(scope(3),parts,rs.filter((_,i)=>m&(1<<i))),m===7);
assert(admit(scope(3),parts,rs.slice().reverse()));
for(let bit=0;bit<512;bit++){let bad=rs.slice(),sig=Buffer.from(rs[1].sig);sig[bit>>3]^=1<<(bit&7);bad[1]={...rs[1],sig};assert(!admit(scope(3),parts,bad))}
const foreign=load(scope(4),parts);
assert(!admit(scope(4),parts,rs.map((r,i)=>({...r,record:Buffer.concat([foreign,parts[i]])}))));
assert(!admit(scope(3),parts,[rs[0],rs[0],rs[2]]));
assert(!admit(scope(3),parts,[rs[0],{...rs[1],sig:Buffer.alloc(63)},rs[2]]));
const k=parts[1].subarray(0,24).toString('hex');
const next=Buffer.from(parts[1]);next.writeBigUInt64BE(next.readBigUInt64BE(16)+1n,16);
const newKey=next.subarray(0,24).toString('hex');
const wrong=new Map(keys);wrong.delete(k);wrong.set(newKey,keys.get(k));assert(!admit(scope(3),parts,rs,wrong));
const extra=new Map(keys);extra.set(newKey,keys.get(k));assert(!admit(scope(3),parts,rs,extra));
assert(admit(scope(3),parts,rs,new Map([...keys].reverse())));
const alias=new Map(keys);alias.set(k,keys.get(parts[0].subarray(0,24).toString('hex')));assert(!admit(scope(3),parts,rs,alias));
const missing=new Map(keys);missing.delete(k);assert(!admit(scope(3),parts,rs,missing));
console.log('WASM_EXACT_ENROLLMENT_PASS epoch=1 extra=1 alias=1 order=1 guest_atto=0');
console.log('WASM_SIGNED_HOST_PASS goldens=3 subsets=8 bitflips=512 guest_atto=0');

const malformed=[
  [scope(3).subarray(0,47),parts,rs],
  [Buffer.concat([scope(3),parts[0]]),parts,rs],
  [Buffer.alloc(1<<20),parts,rs],
  [null,parts,rs],[scope(3),null,rs],[scope(3),parts,null],
  [scope(3),[parts[0],Buffer.alloc(1<<20),parts[2]],rs],
  [scope(3),parts,[rs[0],null,rs[2]]],
  [scope(3),parts,[rs[0],{...rs[1],record:Buffer.alloc(1<<20)},rs[2]]],
  [scope(3),parts,[rs[0],{...rs[1],sig:Buffer.alloc(1<<20)},rs[2]]],
  [scope(3),parts,rs,null],
];
for(const args of malformed){
  assert(admit(scope(3),parts,rs));assert.equal(admit(...args),false);
  assert.deepEqual(input,Buffer.alloc(input.length));assert.deepEqual(ev,Buffer.alloc(ev.length));assert.deepEqual(out,Buffer.alloc(out.length));
}
assert(admit(scope(3),parts,rs));
console.log('WASM_SIGNED_SCOPE_WIDTH_PASS malformed=11 guest_atto=0');
