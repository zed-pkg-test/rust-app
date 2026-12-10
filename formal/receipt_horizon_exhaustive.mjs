// Independent exhaustive finite-state check for the receipt-horizon SMT model.
// The bounds are deliberately small; this is a bounded model check, not a proof
// of the 64-bit implementation or Java's CAS progress.
import assert from 'node:assert/strict';
let states=0,pre=0,headroomAdmits=0,denials=0,exhaustedLocalAdmits=0,fresh=0;
for(let limit=2;limit<=8;limit++)
 for(let issued=0;issued<=limit;issued++)
  for(let r0=0;r0<limit;r0++)
   for(let r1=0;r1<limit;r1++)
    for(let a0=0;a0<=1;a0++)
     for(let a1=0;a1<=1;a1++)
      for(let fit=0;fit<=1;fit++)
       for(let selected=0;selected<=1;selected++){
        if(r0+r1+a0+a1>issued)continue;
        if(a0&&!(r0+1<limit))continue;
        if(a1&&!(r1+1<limit))continue;
        states++;
        const global=!!(fit&&selected&&issued<limit&&(!a0||!a1));
        const local=!!(fit&&selected&&((!a0&&r0+1<limit)||(!a1&&r1+1<limit)));
        if(issued<limit){
          pre++;
          assert.equal(global,local,'pre-exhaustion admission equivalence');
          if(fit&&selected&&(!a0||!a1)){
            headroomAdmits++;
            assert.equal(local,true,'free per-slot generation cannot deny while global headroom remains');
          }
        }
        if(!fit||!selected||(a0&&a1)){
          denials++;
          assert.equal(global,false,'global rejects invalid request');
          assert.equal(local,false,'local rejects invalid request');
        }
        if(issued===limit){
          assert.equal(global,false,'global issuer is exhausted');
          if(local)exhaustedLocalAdmits++;
        }
        if(issued===0&&r0===0&&r1===0&&!a0&&!a1&&fit&&selected&&global&&local)fresh++;
       }
assert.equal(states,5320);
assert.equal(pre,3500);
assert.equal(headroomAdmits,749);
assert.equal(denials,4200);
assert.equal(exhaustedLocalAdmits,356);
assert.equal(fresh,7);
console.log('RECEIPT_HORIZON_ENUM_PASS states=5320 pre_exhaustion=3500 mismatches=0 headroom_admits=749 rejected=4200 exhausted_local_admits=356 fresh_witnesses=7');
