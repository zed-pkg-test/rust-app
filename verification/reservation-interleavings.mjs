// Abstract two-pool admission with two overlapping requests. No runtime refinement.
import assert from 'node:assert/strict';
const ops=['A.prepare','A.commit','B.prepare','B.commit','release'];
function orders(prefix=[],rest=ops){
 if(!rest.length)return [prefix];
 return rest.flatMap(op=>op.endsWith('.commit')&&rest.includes(op[0]+'.prepare')?[]:orders([...prefix,op],rest.filter(x=>x!==op)));
}
const histories=orders();
function execute(order,cap,peer,req,mut=''){
 let u=[...peer],released=false;
 const prepared={},results={};
 const fits=(a,b)=>a.every((v,i)=>v+b[i]<=cap[i]);
 for(const op of order){
  if(op==='release'){if(!released){u=u.map((v,i)=>v-peer[i]);released=true;}continue;}
  const [id,stage]=op.split('.');
  if(stage==='prepare'){prepared[id]=fits(u,req[id]);continue;}
  const accepted=mut==='stale'?prepared[id]:mut==='omit_second'?u[0]+req[id][0]<=cap[0]:fits(u,req[id]);
  results[id]=accepted;
  if(accepted)u=u.map((v,i)=>v+req[id][i]);
  else if(mut==='partial')u[0]+=req[id][0];
 }
 return {u,results};
}
// Sequential specification, independent enumeration constrained by real-time precedence.
function admits(order,cap,peer,req,observed){
 const intervals=Object.fromEntries(['A','B'].map(k=>[k,[order.indexOf(k+'.prepare'),order.indexOf(k+'.commit')]]));
 const j=order.indexOf('release');intervals.R=[j,j];
 const permutations=[['A','B','R'],['A','R','B'],['B','A','R'],['B','R','A'],['R','A','B'],['R','B','A']];
 return permutations.some(seq=>{
  for(const a of seq)for(const b of seq)if(intervals[a][1]<intervals[b][0]&&seq.indexOf(a)>seq.indexOf(b))return false;
  let used=[...peer];const results={};
  for(const id of seq){if(id==='R'){used=used.map((x,i)=>x-peer[i]);continue;}const v=req[id];const ok=v.every((x,i)=>x<=cap[i]-used[i]);results[id]=ok;if(ok)used=used.map((x,i)=>x+v[i]);}
  return ['A','B'].every(k=>results[k]===observed.results[k])&&used.every((v,i)=>v===observed.u[i]);
 });
}
const controls=new Map();let checked=0,configurations=0;
for(let ca=1;ca<=3;ca++)for(let cb=1;cb<=3;cb++)for(let pa=0;pa<=ca;pa++)for(let pb=0;pb<=cb;pb++)
for(let a=1;a<=2;a++)for(let b=1;b<=2;b++)for(let x=1;x<=2;x++)for(let y=1;y<=2;y++){
 const cap=[ca,cb],peer=[pa,pb],req={A:[a,b],B:[x,y]};configurations++;
 for(const order of histories){const observed=execute(order,cap,peer,req);assert.ok(admits(order,cap,peer,req,observed));checked++;
 for(const mut of ['stale','omit_second','partial'])if(!controls.has(mut)){const m=execute(order,cap,peer,req,mut);if(!admits(order,cap,peer,req,m))controls.set(mut,{order,cap,peer,req,observed:m});}}
}
assert.equal(controls.size,3);
console.log(`configurations=${configurations} schedules=${histories.length} histories=${checked} non_linearizable=0 controls=${controls.size}`);
for(const [name,witness] of controls)console.log(name,JSON.stringify(witness));
