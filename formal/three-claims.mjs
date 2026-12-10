// Independent finite-state model, not production allocator refinement.
import assert from 'node:assert/strict';
const pairs = [[1,1],[1,2],[2,1],[2,2]];
const mutations = ['omit_pool_b','early_failure_refund','early_live_refund'];
function usage(s, req) {
  return [0,1].map(j => s.reduce((sum,p,i) => sum + (p ? req[i][j] : 0),0));
}
function step(s,i,op,req,cap,mut='') {
  const p=s[i], u=usage(s,req), [a,b]=req[i];
  let n=p;
  if(op===0 && p===0 && u[0]+a<=cap[0] && (mut==='omit_pool_b' || u[1]+b<=cap[1])) n=1;
  else if(op===1 && p===1) n=2;
  else if(op===2 && p===1) n=mut==='early_failure_refund'?0:6;
  else if(op===3 && p===2) n=3;
  else if(op===4 && p===2) n=4;
  else if(op===5 && p===3) n=5;
  else if(op===5 && p===4) n=6;
  else if(op===6 && p===5) n=6;
  else if(op===7 && (p===6 || (mut==='early_live_refund' && p===2))) n=0;
  return s.map((v,k)=>k===i?n:v);
}
function defect(s,t,i,op,req,cap) {
  const u=usage(s,req),v=usage(t,req),p=s[i],n=t[i];
  if(v.some((x,j)=>x<0 || x>cap[j])) return 'capacity';
  if([2,3,4,5].includes(p) && n===0) return 'live refund';
  if(op===2 && p===1 && n!==6) return 'failure ordering';
  if(p!==0 && n!==0 && v.some((x,j)=>x!==u[j])) return 'internal charge';
  if(p===0 && n!==0 && v.some((x,j)=>x!==u[j]+req[i][j])) return 'atomic charge';
  if(p!==0 && n===0 && v.some((x,j)=>x!==u[j]-req[i][j])) return 'peer charge';
  if(s.some((x,k)=>k!==i && x!==t[k])) return 'peer phase';
  return null;
}
let configs=0, states=0, transitions=0;
const caught=new Map();
for(const a of pairs) for(const b of pairs) for(const c of pairs)
for(let ca=1;ca<=4;ca++) for(let cb=1;cb<=4;cb++) {
  const req=[a,b,c],cap=[ca,cb],q=[[0,0,0]],seen=new Set(['0,0,0']);
  configs++;
  for(let k=0;k<q.length;k++) {
    const s=q[k]; states++;
    for(let i=0;i<3;i++) for(let op=0;op<8;op++) {
      const t=step(s,i,op,req,cap),key=t.join(','); transitions++;
      assert.equal(defect(s,t,i,op,req,cap),null);
      for(const mut of mutations) if(!caught.has(mut)) {
        const m=step(s,i,op,req,cap,mut),reason=defect(s,m,i,op,req,cap);
        if(reason) caught.set(mut,{s,m,i,op,req,cap,reason});
      }
      if(!seen.has(key)) { seen.add(key); q.push(t); }
    }
  }
}
assert.deepEqual([configs,states,transitions,caught.size],[1024,48184,1156416,3]);
console.log(`configurations=${configs} reachable_state_instances=${states} transitions=${transitions} violations=0 controls=${caught.size}`);
for(const [mut,witness] of caught) console.log(mut,JSON.stringify(witness));
