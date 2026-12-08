import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const {instance}=await WebAssembly.instantiate(readFileSync(process.argv[2]));
const max=(1n<<64n)-1n;
const values=[0n,1n,2n,(1n<<53n)+1n,1n<<63n,max-1n,max];
let counts=[0,0,0,0,0];
for(let mask=0;mask<128;mask++) {
 const [compact,auth,ack,live,existing,exact,commit]=Array.from({length:7},(_,i)=>(mask>>i)&1);
 for(const high of values)for(const floor of values)for(const epoch of values){
  let expected=0;
  if(auth && floor<=high && (!existing||(floor<epoch&&epoch<=high))){
   if(compact){if(ack){if(epoch===floor)expected=2;else if(epoch===high&&!live&&commit)expected=4;}}
   else if(epoch!==0n){if(epoch<=floor)expected=3;else if(existing)expected=exact?2:0;else if(commit&&epoch-high===1n)expected=1;}
  }
  const got=instance.exports.retire_gate(compact,auth,ack,live,existing,exact,commit,high,floor,epoch);
  assert.equal(got,expected);counts[got]++;
 }
}
console.log(JSON.stringify({cases:counts.reduce((a,b)=>a+b,0),denied:counts[0],applied:counts[1],replay:counts[2],expired:counts[3],compacted:counts[4]}));
