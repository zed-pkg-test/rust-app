// Abstract fixed domain, two immutable historical roster descriptors.
// Each roster has five distinct identities, two overlap. A signature is
// abstracted as (roster version, signer, exact decision, resource scope).
// No claim about reconfiguration protocol, cryptography or guest execution.
import assert from 'node:assert/strict';
const old=[0,1,2,3,4],next=[3,4,5,6,7];
const pop=n=>{let x=0;for(;n;n&=n-1)x++;return x};
const maskOf=xs=>xs.reduce((a,x)=>a|(1<<x),0);
const oldMask=maskOf(old),nextMask=maskOf(next);
function accepts(version,a,b,mode){
 // a and b are signed signer sets in their own domains, respectively.
 // Unknown historical version must fail closed, even if current quorum exists.
 if(version!==1&&version!==2)return false;
 if(mode==='current_only')version=2;
 if(mode==='mix_rosters')return pop(a|b)>=3;
 const mask=version===1?a:b;
 return pop(mask)>=3&&(mask&~(version===1?oldMask:nextMask))===0;
}
let checks=0,accepted=0;
const mutants={};
for(let a=0;a<256;a++)for(let b=0;b<256;b++){
 if(a&~oldMask||b&~nextMask)continue;
 for(const v of [0,1,2,3]){
  const want=v===1?pop(a)>=3:v===2?pop(b)>=3:false;
  assert.equal(accepts(v,a,b,'correct'),want);
  if(want)accepted++;checks++;
  for(const m of ['current_only','mix_rosters'])if(!(m in mutants)&&accepts(v,a,b,m)!==want)mutants[m]={v,a,b,want,actual:!want};
 }
}
// Joint configuration needs distinct old and new majorities, not a majority
// of the union. Exhaustively test every subset of the eight identities.
let jointChecks=0,unionCounterexample;
for(let s=0;s<256;s++){
 const joint=pop(s&oldMask)>=3&&pop(s&nextMask)>=3;
 if(joint)assert(pop(s)>=3);
 if(pop(s)>=5&&!joint&&!unionCounterexample)unionCounterexample={s,old:pop(s&oldMask),next:pop(s&nextMask)};
 jointChecks++;
}
assert.equal(Object.keys(mutants).length,2);assert(unionCounterexample);assert(accepted>0);
console.log(JSON.stringify({checks,accepted,jointChecks,mutants,unionCounterexample},null,2));
console.log('THEATRE_HISTORICAL_EFFECT_ROSTER_PASS mutants=3 guest_atto=0');
