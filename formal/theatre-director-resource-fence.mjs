// MODEL ONLY. One resource/operation, two Director epochs, atomic resource-side current-authority check, durable subscriber dedup. No actual provider or liveness claim.
console.log(JSON.stringify((function run(){
 // One resource, one operation, two generations; authenticated authority at
 // the resource commit point is abstracted as a linearizable shared transition.
 // Current Director epoch, local reservation epoch, acquired, applied count,
 // terminal disposition (0 none 1 commit 2 abort), retired, outbox, delivered,
 // subscriber durable dedup, pending delivery, coordinator online.
 const initial=[1,0,0,0,0,0,0,0,0,0,1];
 function explore(bug="none"){
  const q=[{s:initial,p:-1,e:"initial"}],seen=new Set([initial.join(",")]);let edges=0;const cover={};
  for(let j=0;j<q.length;j++){
   const {s}=q[j],[authority,local,acquired,applied,decision,retired,outbox,delivered,dedup,pending,online]=s;
   const add=(e,changes)=>{const t=s.slice();for(const [k,v] of changes)t[k]=v;edges++;cover[e]=(cover[e]||0)+1;const key=t.join(",");if(!seen.has(key)){seen.add(key);q.push({s:t,p:j,e})}};
   const bad=(why)=>{let trace=[];for(let k=j;k>=0;k=q[k].p)trace.push(q[k].e);return{bug,why,trace:trace.reverse()}};
   if(applied>1)return bad("duplicate effect");
   if(applied&&decision!==1)return bad("effect without commit");
   if(retired&&(!decision||decision===1&&!applied))return bad("premature retirement");
   if(outbox&&(!retired||decision!==1))return bad("premature publication");
   if(delivered>1)return bad("duplicate subscriber effect");
   if(delivered&&!outbox)return bad("delivery before committed publication");
   // Encode stale effect as an impossible marker; assert at transition itself
   // so a later adoption cannot conceal an invalid success.
   if(local===3)return bad("stale resource authority admitted");
   if(online&&!acquired&&!retired)add("reserve",[[1,authority],[2,1]]);
   if(authority===1)add("Director takeover",[[0,2]]);
   if(online)add("crash",[[10,0]]);else add("restart",[[10,1]]);
   if(online&&acquired&&!retired&&local!==authority)add("adopt current reservation",[[1,authority]]);
   if(online&&acquired&&!decision&&local===authority){add("commit",[[4,1]]);add("abort",[[4,2]])}
   for(const caller of [1,2]){
    if(acquired&&!retired&&local===caller&&(caller===authority||bug==="local_only")){
     if(caller!==authority){add("delayed stale mutation",[[1,3]]);continue}
     if((decision===1||bug==="uncommitted_apply")&&(!applied||bug==="duplicate_apply"))add("apply",[[3,applied+1]]);
     if(decision===2||decision===1&&applied||bug==="early_retire")add("retire",[[5,1]]);
    }
   }
   if(!outbox&&(retired&&decision===1||bug==="early_publish"&&decision===1))add("publish outbox",[[6,1]]);
   if(outbox&&!pending)add("deliver or redeliver",[[9,1]]);
   if(pending){
    if(!dedup||bug==="no_dedup")add("subscriber atomic effect",[[7,delivered+1],[8,1],[9,0]]);
    else add("dedup replay",[[9,0]]);
    add("lost delivery",[[9,0]]);
   }
  }
  if(bug!=="none")throw Error("undetected "+bug);
  for(const e of ["Director takeover","adopt current reservation","apply","retire","publish outbox","subscriber atomic effect","dedup replay","crash","restart"])if(!cover[e])throw Error("vacuous "+e);
  return{bug,states:q.length,edges,cover};
 }
 return [explore(),...["local_only","uncommitted_apply","duplicate_apply","early_retire","early_publish","no_dedup"].map(explore)];
})(),null,2));
