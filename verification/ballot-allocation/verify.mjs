import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const {instance:{exports:x}}=await WebAssembly.instantiate(readFileSync(process.argv[2]));
const R=65536n,M=(1n<<64n)-1n;
const values=[0n,1n,65535n,65536n,65537n,65538n,131071n,131072n,(1n<<53n)-1n,(1n<<53n)+1n,(1n<<63n)-1n,1n<<63n,M-65536n,M-1n,M];
let cases=0,accepted=0;
function check(last,floor,id){
 const p=BigInt(id),bound=last>floor?last:floor;
 let want=0n;
 if(p>0n&&p<R&&(last===0n||(last>=R&&last%R===p))){
  let q=bound/R; if(q<1n)q=1n;
  let candidate=q*R+p; if(candidate<=bound)candidate+=R;
  if(candidate<=M)want=candidate;
 }
 const got=BigInt.asUintN(64,x.allocate_ballot(last,floor,id));
 assert.equal(got,want); cases++;accepted+=Number(got!==0n);
}
for(const last of values)for(const floor of values)for(const id of [0,1,2,7,32768,65534,65535,65536])check(last,floor,id);
let state=0x123456789abcdefn;
function random(){state=(state*6364136223846793005n+1442695040888963407n)&M;return state;}
for(let i=0;i<10000;i++){
 const id=Number(random()%65535n)+1;
 const last=(random()&~65535n)|BigInt(id);
 check(i%3===0?0n:last,random(),id);
}
console.log(JSON.stringify({cases,accepted,denied:cases-accepted}));
