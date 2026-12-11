// HOST_ONLY: atomic finite transition model; no native allocator or mailbox implementation proof.
function verify(){
 const assert=(b,m)=>{if(!b)throw Error(m)},copy=s=>JSON.parse(JSON.stringify(s)),key=JSON.stringify;
 const MAX=3, ops=["alloc","prepare","abort","commit","consume","drop","scrub","trim","fill","clear"];
 const init={phase:"empty",owner:-1,epoch:0,seq:0,pending:0,mail:[0,0],foreign:[0,0],owned:[0,0],reserved:[0,0],physical:0};
 const mutations=["ignore-operation","ignore-epoch","reuse-operation","commit-full","abort-owner","refund-retained"];
 function step(s,o,mut=""){
  const n=copy(s),a=o.a,b=1-a;
  switch(o.k){
   case "alloc":if(!["empty","cached"].includes(s.phase)||s.epoch===MAX||s.owned[a]+s.reserved[a]>=1)return null;
    n.phase="owned";n.owner=a;n.epoch++;n.seq=0;n.pending=0;n.owned[a]++;n.physical=1;break;
   case "prepare":if(s.phase!=="owned"||s.owner!==a||s.seq===MAX||s.owned[b]+s.reserved[b]>=1||s.mail[a])return null;
    n.phase="escrow";n.seq+=mut==="reuse-operation"&&s.seq>0?0:1;n.pending=n.seq;n.reserved[b]++;break;
   case "abort":case "commit":
    if(s.phase!=="escrow"||s.owner!==a||(o.e!==s.epoch&&mut!=="ignore-epoch")||(o.t!==s.pending&&mut!=="ignore-operation"))return null;
    if(o.k==="commit"&&s.mail[b]+s.foreign[b]>=1&&mut!=="commit-full")return null;
    n.pending=0;n.reserved[b]--;n.phase="owned";
    if(o.k==="commit"||mut==="abort-owner"){n.owner=b;n.owned[a]--;n.owned[b]++;if(o.k==="commit")n.mail[b]++}
    break;
   case "consume":if(!s.mail[a]||s.phase!=="owned"||s.owner!==a)return null;n.mail[a]--;break;
   case "drop":if(s.phase!=="owned"||s.owner!==a||s.mail[a])return null;n.phase="dirty";break;
   case "scrub":if(s.phase!=="dirty"||s.owner!==a)return null;n.owned[a]--;n.owner=-1;n.phase="cached";if(mut==="refund-retained")n.physical=0;break;
   case "trim":if(s.phase!=="cached")return null;n.phase="empty";n.physical=0;break;
   case "fill":if(s.mail[a]+s.foreign[a]>=1)return null;n.foreign[a]++;break;
   case "clear":if(!s.foreign[a])return null;n.foreign[a]--;break;
   default:throw Error(o.k)
  }return n;
 }
 function inv(s){
  const owns=["owned","escrow","dirty"].includes(s.phase);
  assert(s.epoch>=0&&s.epoch<=MAX&&s.seq>=0&&s.seq<=MAX,"generation");
  assert(s.physical===(s.phase==="empty"?0:1),"physical backing");
  assert(owns?[0,1].includes(s.owner):s.owner===-1,"owner");
  for(let a=0;a<2;a++){
   assert(s.owned[a]===(owns&&s.owner===a?1:0),"unique ownership");
   assert(s.reserved[a]===(s.phase==="escrow"&&s.owner!==a?1:0),"reservation");
   assert(s.owned[a]+s.reserved[a]<=1,"quota");
   assert(s.mail[a]+s.foreign[a]<=1&&s.mail[a]>=0&&s.foreign[a]>=0,"mailbox capacity");
   assert(!s.mail[a]||(s.phase==="owned"&&s.owner===a),"mail authority");
  }
  assert(s.phase==="escrow"?s.pending===s.seq&&s.pending>0:s.pending===0,"pending identity");
 }
 function relation(s,o,n){
  if(!n)return true;
  try{inv(n)}catch{return false}
  if(o.k==="prepare")return n.seq===s.seq+1;
  if(o.k==="abort"||o.k==="commit")return o.e===s.epoch&&o.t===s.pending&&n.owner===(o.k==="abort"?o.a:1-o.a)&&n.physical===s.physical;
  return true;
 }
 const actions=[];for(const k of ops)for(let a=0;a<2;a++)if(k==="abort"||k==="commit"){for(let e=1;e<=MAX;e++)for(let t=1;t<=MAX;t++)actions.push({k,a,e,t})}else actions.push({k,a});
 const seen=new Set([key(init)]),todo=[init],kills=Object.fromEntries(mutations.map(x=>[x,0]));let checked=0,accepted=0,staleEpoch=0,staleOp=0,full=0,repeated=0;
 for(let i=0;i<todo.length;i++){const s=todo[i];inv(s);for(const o of actions){checked++;const before=key(s),n=step(s,o);assert(key(s)===before,"input mutation");assert(relation(s,o,n),"transition "+key({s,o,n}));
  if(n){accepted++;if(o.k==="prepare"&&s.seq>0)repeated++;const k=key(n);if(!seen.has(k)){seen.add(k);todo.push(n)}}else if(s.phase==="escrow"&&s.owner===o.a&&["abort","commit"].includes(o.k)){if(o.e!==s.epoch)staleEpoch++;else if(o.t!==s.pending)staleOp++;else if(o.k==="commit"&&s.foreign[1-o.a])full++}
  for(const m of mutations){const bad=step(s,o,m);if(bad&&!relation(s,o,bad))kills[m]++}
 }}
 assert(staleEpoch&&staleOp&&full&&repeated,"coverage");for(const m of mutations)assert(kills[m]>0,"surviving "+m);
 return {states:seen.size,actions:actions.length,checked,accepted,staleEpoch,staleOp,full,repeated,kills};
}
console.log(JSON.stringify(verify()));
