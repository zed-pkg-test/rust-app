// Bounded abstract ledger identities, serial saturation and tenant quarantine.
// Serial execution only; not proof of physical I/O completion or actual Wasmtime.
function verifyReceipt(){
 const check=(b,m)=>{if(!b)throw Error(m)};
 function explore(cap,lim,mutant=""){
  const initial={ledgers:[{next:1,phase:0,gen:1,pending:[]},{next:1,phase:0,gen:1,pending:[]}],tokens:[]};
  const key=s=>JSON.stringify(s),states=[initial],seen=new Set([key(initial)]);let edges=0,accepted=0,denied=0;
  const tokenKey=t=>((t.l*2+t.gen-1)*(lim-1)+t.serial-1);
  const inv=s=>{
   for(let l=0;l<2;l++){
    const x=s.ledgers[l];check(x.pending.length<=cap,"capacity");check(x.next>=1&&x.next<=lim,"issuer range");
    check(new Set(x.pending.map(p=>p.op)).size===x.pending.length,"duplicate operation");
    check(x.phase!==2||!x.pending.length,"destroy with debt");
    check(x.pending.every(p=>p.serial>0&&p.serial<x.next&&s.tokens.some(t=>t.l===l&&t.gen===x.gen&&t.op===p.op&&t.serial===p.serial)),"serial membership");
   }
   check(new Set(s.tokens.map(tokenKey)).size===s.tokens.length,"reissued receipt");
  };
  const actions=[];
  for(let l=0;l<2;l++){
   for(const op of ["fail","destroy","reopen"])actions.push([op,l,0]);
   for(let j=1;j<=2;j++)actions.push(["register",l,j]);
   for(let j=0;j<4*(lim-1);j++)actions.push(["complete",l,j]);
  }
  for(let k=0;k<states.length;k++)for(const [op,l,j] of actions){
   const s=states[k],n=JSON.parse(key(s)),a=s.ledgers[l],b=n.ledgers[l];let ok=false;
   if(op==="register"&&a.phase===0&&a.pending.length<cap&&!a.pending.some(p=>p.op===j)&&a.next<lim){
    const serial=b.next++;b.pending.push({op:j,serial});b.pending.sort((a,b)=>a.op-b.op);
    n.tokens.push({l,gen:b.gen,op:j,serial});n.tokens.sort((a,b)=>tokenKey(a)-tokenKey(b));ok=true;
   }
   if(op==="complete"&&a.phase!==2){
    const t=s.tokens.find(t=>tokenKey(t)===j);
    if(t){
     const ix=b.pending.findIndex(p=>p.op===t.op&&(mutant==="ignore-serial"||p.serial===t.serial));
     if(ix>=0&&(mutant==="ignore-ledger"||t.l===l)&&(mutant==="ignore-generation"||t.gen===a.gen)){
      check(t.l===l&&t.gen===a.gen&&b.pending[ix].serial===t.serial,"stale or foreign completion");
      b.pending.splice(ix,1);ok=true;
     }
    }
   }
   if(op==="fail"&&a.phase===0){b.phase=a.pending.length&&mutant!=="early-retire"?1:2;ok=true;}
   if(op==="destroy"&&a.phase===1&&a.pending.length===0){b.phase=2;ok=true;}
   if(op==="reopen"&&a.phase===2&&a.gen===1){b.gen=2;b.phase=0;b.next=1;ok=true;}
   inv(n);edges++;if(ok)accepted++;else{denied++;check(key(n)===key(s),"denial changed state");}
   const id=key(n);if(!seen.has(id)){seen.add(id);states.push(n);}
  }
  return {cap,lim,states:states.length,edges,accepted,denied};
 }
 const profiles=[[1,2],[1,3],[2,3]].map(([c,l])=>explore(c,l)),controls={};
 for(const m of ["ignore-serial","ignore-ledger","ignore-generation","early-retire"]){try{explore(1,3,m);controls[m]="ESCAPED"}catch(e){controls[m]=e.message}check(controls[m]!=="ESCAPED","undetected "+m);}
 return {profiles,controls};
}
console.log(JSON.stringify(verifyReceipt()));
