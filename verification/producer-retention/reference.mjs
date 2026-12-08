// Independent BigInt reference, not Atto-generated JavaScript or runtime storage.
import assert from 'node:assert/strict';
export function gate(auth,scope,commit,live,high,floor,first,second,target){
 const max=(1n<<64n)-1n;
 if(![high,floor,first,second,target].every(x=>typeof x==='bigint'&&x>=0n&&x<=max))return 0;
 if(!auth||!scope||floor>high||first<floor||second<floor||first>high||second>high)return 0;
 if(target===floor)return 2;
 return commit&&!live&&target===high&&first===target&&second===target?1:0;
}
const values=[0n,1n,2n,9007199254740993n,1n<<63n,(1n<<64n)-1n];
const counts=[0,0,0];
for(let mask=0;mask<16;mask++){
 const [a,s,c,l]=Array.from({length:4},(_,i)=>Boolean((mask>>i)&1));
 for(const h of values)for(const f of values)for(const w1 of values)for(const w2 of values)for(const t of values){
  const valid=a&&s&&f<=h&&[w1,w2].every(w=>w>=f&&w<=h);
  const expected=!valid?0:t===f?2:(!l&&c&&t===h&&[w1,w2].every(w=>w>=t)?1:0);
  const actual=gate(a,s,c,l,h,f,w1,w2,t);assert.equal(actual,expected);counts[actual]++;
 }
}
for(const bad of [-1n,1n<<64n,1,NaN,'1',null])assert.equal(gate(true,true,true,false,bad,0n,0n,0n,0n),0);
console.log(JSON.stringify({cases:counts.reduce((x,y)=>x+y),denied:counts[0],compacted:counts[1],replay:counts[2],malformed:6}));
