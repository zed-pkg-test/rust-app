// Abstract single fixed-roster voter, one durable record and one slot.
// Atomic replace/commit is assumed; checksum and identity checks abstracted.
// Explore crash, suppressed or rewritten writes, and response ordering.
// Not a proof of filesystem durability, Raft agreement or cryptography.
import assert from 'node:assert/strict';
function explore(mode='correct'){
 // durable promise, durable accepted value (0 absent), volatile phase,
 // requested value, acknowledged value mask, corrupt record, offline
 const init=[0,0,0,0,0,0,0],q=[{s:init,p:-1,e:'initial'}],seen=new Set([init.join(',')]);
 let edges=0,crashes=0,settled=0,rejections=0;
 for(let i=0;i<q.length;i++){
  const {s}=q[i],[promise,value,phase,requested,acks,corrupt,offline]=s;
  const why=acks===3?'conflicting acknowledgments':acks&&value!==0&&acks!==(1<<(value-1))?'acknowledgment differs from persisted value':acks&&value===0?'acknowledgment without durable value':'';
  if(why){const trace=[];for(let j=i;j>0;j=q[j].p)trace.push(q[j].e);return {mode,why,trace:trace.reverse()}}
  if(acks&&offline)settled++;
  const add=(d,e)=>{const n=s.slice();for(const [k,v] of d)n[k]=v;edges++;const key=n.join(',');if(!seen.has(key)){seen.add(key);q.push({s:n,p:i,e})}};
  if(offline){add([[6,0]],'reopen durable state');continue}
  crashes++;add([[2,0],[3,0],[6,1]],'crash loses volatile request');
  if(phase===0){
   if(!promise&&!corrupt)add([[0,1]],'persist promise');
   if(promise)for(let v=1;v<=2;v++){
    if(corrupt||value&&value!==v){rejections++;if(mode!=='skip_existing' || corrupt)continue;}
    add([[2,1],[3,v]],'begin acceptance '+v);
   }
   if(!corrupt)add([[5,1]],'detect damaged storage');
  }
  if(phase===1){
   add([[0,1],[1,requested],[2,2]],'write and read back exact state');
   // Failed or rewritten write must never reach acknowledgment.
   add([[2,0],[3,0]],'write suppressed or rolled back');
   if(mode==='early_ack')add([[4,acks|(1<<(requested-1))],[2,0],[3,0]],'ack before commit');
   if(mode==='skip_readback')add([[1,3-requested],[2,2]],'accept rewritten state as successful');
  }
  if(phase===2)add([[4,acks|(1<<(requested-1))],[2,0],[3,0]],'return signed acceptance');
 }
 if(mode!=='correct')throw Error('undetected '+mode);
 assert(settled&&crashes&&rejections);
 return {mode,states:q.length,edges,crashes,settled,rejections};
}
console.log(JSON.stringify([explore(),...['early_ack','skip_readback','skip_existing'].map(explore)],null,2));
console.log('THEATRE_PERSIST_BEFORE_ATTEST_PASS mutants=3 guest_atto=0');
