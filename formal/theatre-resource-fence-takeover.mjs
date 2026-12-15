// Two independent prepared resources, two incarnations, one committed effect.
// Trusted monotone fence installation; no cross-resource atomicity or liveness.
// Applied bits and historical effect counts model durable per-resource records.
function explore(mode="correct"){
 // [f0,f1,owner0,owner1,applied0,applied1,count0,count1,newActive,published,staleAccepted]
 const initial=[1,1,1,1,0,0,0,0,0,0,0],q=[{s:initial,p:-1,e:"initial"}],seen=new Set([initial.join(",")]);
 let edges=0,partial=0,completed=0,blocked=0;
 for(let i=0;i<q.length;i++){
  const {s}=q[i];
  const why=s[10]?"stale effect after resource fence":s[6]>1||s[7]>1?"duplicate durable effect":s[8]&&(s[0]!==2||s[1]!==2||s[2]!==2||s[3]!==2)?"new owner activated before all fences and adoptions":s[9]&&(!s[8]||!s[4]||!s[5])?"premature publication":"";
  if(why){const trace=[];for(let j=i;j>0;j=q[j].p)trace.push(q[j].e);return {mode,why,trace:trace.reverse()}}
  if(s[0]!==s[1]||s[2]!==s[3])partial++;
  if(s[9])completed++;
  const add=(d,e)=>{const t=s.slice();for(const [k,v] of d)t[k]=v;edges++;const key=t.join(",");if(!seen.has(key)){seen.add(key);q.push({s:t,p:i,e})}};
  for(let j=0;j<2;j++){
   if(s[j]===1)add([[j,2]],"durably install fence "+j);
   if(s[j]===2&&s[j+2]===1)add([[j+2,2],...(mode==="drop_applied"?[[j+4,0]]:[])],"adopt reservation "+j);
   for(let epoch=1;epoch<=2;epoch++){
    if(epoch===2&&!s[8])continue;
    if(s[j+2]!==epoch)continue;
    if(s[j]!==epoch){blocked++;if(mode!=="skip_local_fence")continue;}
    if(!s[j+4])add([[j+4,1],[j+6,s[j+6]+1],[10,s[j]!==epoch?1:s[10]]],"apply resource "+j+" epoch "+epoch);
   }
  }
  if(!s[8]&&((s[0]===2&&s[1]===2&&s[2]===2&&s[3]===2)||(mode==="early_activation"&&s[2]===2)))add([[8,1]],"activate successor");
  if(!s[9]&&s[8]&&((s[4]&&s[5])||mode==="early_publish"))add([[9,1]],"publish settlement");
 }
 if(mode!=="correct")throw Error("undetected "+mode);
 if(!partial||!completed||!blocked)throw Error("vacuous");
 return {mode,states:q.length,edges,partial,completed,blocked};
}
console.log(JSON.stringify([explore(),...["skip_local_fence","drop_applied","early_activation","early_publish"].map(explore)],null,2));
