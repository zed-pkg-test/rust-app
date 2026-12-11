// HOST_ONLY: finite atomic transitions for restart fencing and pinned pooled backing.
function verify(){
 const M=2, cp=s=>JSON.parse(JSON.stringify(s)), k=JSON.stringify, check=(v,m)=>{if(!v)throw Error(m)};
 const init={inc:[1,1],alive:[true,true],phase:"empty",owner:-1,oi:0,epoch:0,seq:0,si:0,di:0,pin:0,pinSeq:0,mail:0,physical:0};
 const muts=["stale-stop","stale-access","stale-release","early-scrub","stale-commit","wrong-stop-owner","refund-cache"];
 const current=(s,a,i)=>s.alive[a]&&s.inc[a]===i;
 const auth=(s,a,i)=>s.owner===a&&s.oi===i;
 function step(s,o,m=""){
  const n=cp(s),a=o.a,b=1-a,i=o.i??0;
  switch(o.op){
   case "alloc":if(!current(s,a,i)||!["empty","cached"].includes(s.phase)||s.epoch===M)return null;Object.assign(n,{phase:"owned",owner:a,oi:i,epoch:s.epoch+1,seq:0,pinSeq:0,physical:1});break;
   case "access":if(s.phase!=="owned"||!s.alive[a]||s.owner!==a||(m!=="stale-access"&&(!current(s,a,i)||!auth(s,a,i)||o.e!==s.epoch)))return null;break;
   case "pin":if(s.phase!=="owned"||!current(s,a,i)||!auth(s,a,i)||o.e!==s.epoch||s.pin||s.pinSeq===M||s.mail)return null;n.pinSeq++;n.pin=n.pinSeq;break;
   case "release":if(!s.pin||s.owner!==a||o.t!==s.pin||(m!=="stale-release"&&(!auth(s,a,i)||o.e!==s.epoch)))return null;n.pin=0;break;
   case "prepare":if(s.phase!=="owned"||!current(s,a,i)||!auth(s,a,i)||!s.alive[b]||s.pin||s.mail||s.seq===M)return null;Object.assign(n,{phase:"escrow",seq:s.seq+1,si:i,di:s.inc[b]});break;
   case "commit":case "abort":
    if(s.phase!=="escrow"||s.owner!==a||o.e!==s.epoch||o.t!==s.seq||!s.alive[a]||!s.alive[b]||((o.op!=="commit"||m!=="stale-commit")&&(i!==s.si||o.d!==s.di)))return null;
    if(s.inc[a]!==s.si||s.inc[b]!==s.di)return null;
    Object.assign(n,{phase:"owned",si:0,di:0});if(o.op==="commit")Object.assign(n,{owner:b,oi:s.inc[b],mail:1});break;
   case "consume":if(s.phase!=="owned"||!s.mail||!current(s,a,i)||!auth(s,a,i)||o.e!==s.epoch)return null;n.mail=0;break;
   case "stop":if(!s.alive[a]||(m!=="stale-stop"&&s.inc[a]!==i))return null;n.alive[a]=false;
    if(s.phase==="escrow"){Object.assign(n,{phase:s.owner===a?"dirty":"owned",si:0,di:0});}
    if(s.phase==="owned"&&(auth(s,a,s.inc[a])||m==="wrong-stop-owner"))Object.assign(n,{phase:"dirty",mail:0});
    break;
   case "restart":if(s.alive[a]||s.inc[a]===M)return null;n.inc[a]++;n.alive[a]=true;break;
   case "drop":if(s.phase!=="owned"||!current(s,a,i)||!auth(s,a,i)||o.e!==s.epoch||s.mail)return null;n.phase="dirty";break;
   case "scrub":if(s.phase!=="dirty"||(s.pin&&m!=="early-scrub"))return null;Object.assign(n,{phase:"cached",owner:-1,oi:0,pin:0});if(m==="refund-cache")n.physical=0;break;
   case "trim":if(s.phase!=="cached")return null;Object.assign(n,{phase:"empty",physical:0});break;
   default:throw Error(o.op);
  }return n;
 }
 function valid(s){
  const owns=["owned","escrow","dirty"].includes(s.phase);
  if(s.physical!==(s.phase==="empty"?0:1)||s.epoch<0||s.epoch>M||s.seq<0||s.seq>M||s.pinSeq<0||s.pinSeq>M)return false;
  if(owns?!(s.owner>=0&&s.oi>=1&&s.oi<=s.inc[s.owner]):s.owner!==-1||s.oi!==0)return false;
  if(["owned","escrow"].includes(s.phase)&&!current(s,s.owner,s.oi))return false;
  if(s.phase==="escrow"?(s.si!==s.oi||!current(s,1-s.owner,s.di)||s.pin||s.mail):(s.si!==0||s.di!==0))return false;
  if(s.pin&&(!["owned","dirty"].includes(s.phase)||s.pin!==s.pinSeq||s.mail))return false;
  if(s.mail&&s.phase!=="owned")return false;
  return true;
 }
 function rel(s,o,n){if(!n)return true;if(!valid(n))return false;
  if(o.op==="stop")return current(s,o.a,o.i)&&!(s.phase==="owned"&&s.owner!==o.a&&n.phase!==s.phase);
  if(o.op==="access")return current(s,o.a,o.i)&&auth(s,o.a,o.i)&&o.e===s.epoch;
  if(o.op==="release")return auth(s,o.a,o.i)&&o.e===s.epoch&&o.t===s.pin;
  if(o.op==="commit"||o.op==="abort")return o.i===s.si&&o.d===s.di&&o.e===s.epoch&&o.t===s.seq&&n.physical===s.physical;
  if(o.op==="scrub")return !s.pin&&n.physical===s.physical;
  return true;
 }
 const actions=[{op:"scrub"},{op:"trim"}];
 for(let a=0;a<2;a++){actions.push({op:"restart",a});for(let i=1;i<=M;i++){for(const op of ["alloc","stop","prepare"])actions.push({op,a,i});for(let e=1;e<=M;e++){for(const op of ["access","pin","consume","drop"])actions.push({op,a,i,e});for(let t=1;t<=M;t++){actions.push({op:"release",a,i,e,t});for(let d=1;d<=M;d++)for(const op of ["commit","abort"])actions.push({op,a,i,e,t,d});}}}}
 const todo=[init],seen=new Set([k(init)]),kills=Object.fromEntries(muts.map(x=>[x,0]));let checks=0,accepted=0,oldPinRelease=0,quarantinedRestart=0,staleStops=0;
 for(let at=0;at<todo.length;at++){const s=todo[at];check(valid(s),"invalid state");for(const o of actions){checks++;const n=step(s,o);check(rel(s,o,n),"bad transition "+k({s,o,n}));if(n){accepted++;if(o.op==="release"&&s.inc[o.a]!==o.i)oldPinRelease++;if(o.op==="restart"&&s.phase==="dirty"&&s.pin&&s.owner===o.a)quarantinedRestart++;const id=k(n);if(!seen.has(id)){seen.add(id);todo.push(n)}}else if(o.op==="stop"&&s.alive[o.a]&&s.inc[o.a]!==o.i)staleStops++;
 for(const m of muts){const b=step(s,o,m);if(b&&!rel(s,o,b))kills[m]++;}}}
 check(oldPinRelease&&quarantinedRestart&&staleStops,"missing restart coverage");for(const m of muts)check(kills[m]>0,"surviving "+m);return {states:seen.size,actions:actions.length,checks,accepted,oldPinRelease,quarantinedRestart,staleStops,kills};
}
console.log(JSON.stringify(verify()));
