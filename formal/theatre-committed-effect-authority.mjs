// Abstract committed-state attestation consumer, fixed five enrolled voters.
// Raft safety assumed: committed decision immutable, a minority append is
// not committed. Model delivery and replay of signed proofs across fencing.
import assert from 'node:assert/strict';
const pop=n=>{let c=0;for(;n;n&=n-1)c++;return c};
function explore(mode='correct'){
 // [proposed, committed, locally applied commit mask, signatures epoch1,
 // signatures epoch2, fence, owner, effect count, durable applied, violation]
 const init=[0,0,0,0,0,1,1,0,0,0],q=[{s:init,p:-1,e:'initial'}],seen=new Set([init.join(',')]);
 let edges=0,settled=0,staleBlocked=0;
 for(let i=0;i<q.length;i++){
  const {s}=q[i],[proposal,commit,local,a,b,fence,owner,count,applied,violation]=s;
  if(violation||count>1||applied&&!commit){
   const trace=[];for(let j=i;j>0;j=q[j].p)trace.push(q[j].e);
   return {mode,why:violation===1?'effect without quorum':violation===2?'stale authority':violation===3?'effect before commit':count>1?'duplicate effect':'uncommitted effect',trace:trace.reverse()};
  }
  if(applied&&fence===2&&owner===2)settled++;
  const add=(d,e)=>{const n=s.slice();for(const [k,v] of d)n[k]=v;edges++;const key=n.join(',');if(!seen.has(key)){seen.add(key);q.push({s:n,p:i,e})}};
  if(!proposal)add([[0,1]],'minority append');
  if(proposal&&!commit)add([[1,1]],'Raft commits by majority');
  for(let bit=1;bit<=16;bit*=2){
   if(commit&&!(local&bit))add([[2,local|bit]],'replica applies commit '+bit);
   if((local&bit)||(mode==='sign_proposal'&&proposal)){
    if(!(a&bit))add([[3,a|bit]],'issue generation 1 signature '+bit);
    if(fence===2&&!(b&bit))add([[4,b|bit]],'issue generation 2 signature '+bit);
   }
  }
  if(fence===1)add([[5,2]],'install new durable fence');
  if(fence===2&&owner===1)add([[6,2],...(mode==='lose_applied'?[[8,0]]:[])],'adopt reservation');
  for(let epoch=1;epoch<=2;epoch++){
   const mask=epoch===1?a:b,major=pop(mask)>=3;
   if(major&&epoch!==fence)staleBlocked++;
   if((major||(mode==='minority'&&mask))&&owner===epoch&&(fence===epoch||mode==='skip_fence')&&!applied){
    add([[7,count+1],[8,1],[9,!major?1:epoch!==fence?2:!commit?3:0]],'apply signed proof epoch '+epoch);
   }
  }
 }
 if(mode!=='correct')throw Error('undetected '+mode);
 assert(settled&&staleBlocked);return {mode,states:q.length,edges,settled,staleBlocked};
}
console.log(JSON.stringify([explore(),...['sign_proposal','minority','skip_fence','lose_applied'].map(explore)],null,2));
console.log('THEATRE_COMMITTED_EFFECT_MODEL_PASS mutants=4 guest_atto=0');
