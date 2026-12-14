// Exact bounded rational arithmetic, not compiler execution or a binary64 proof.
function verifyRationalDomain(){
 const numerator=(p,q)=>24n*q**4n-24n*p*q**3n+12n*p*p*q*q-4n*p**3n*q+p**4n;
 const recurrence=(p,q)=>{let total=0n,factorial=1n,power=1n;for(let k=0n;k<=4n;k++){if(k){factorial*=k;power*=-p;}total+=(24n/factorial)*power*q**(4n-k);}return total;};
 const assert=(v,m)=>{if(!v)throw Error(m)};
 let pairs=0,strict=0,mutation=0,maxIntermediate=0n;
 for(let q=1n;q<=128n;q++){
  let previous=24n*q**4n;
  for(let p=0n;p<=q;p++){
   const den=24n*q**4n,halfDen=16n*den,n=numerator(p,q),h=numerator(p,2n*q);
   assert(n===recurrence(p,q)&&h===recurrence(p,2n*q),"factorial recurrence");
   assert(n>0n&&n<=den&&h>0n&&h<=halfDen,"decay interval");
   assert(n<=previous,"monotonic full step");if(p>0n){assert(n<previous,"strict decay");strict++;}
   previous=n;
   const d=n*256n*den-h*h;
   assert(d>=0n&&128n*d*q**5n>=h*p**5n*halfDen,"step-doubling lower bound");
   const p2=p*p,q2=q*q,a=24n*q2*q2,b=24n*p*q2*q,c=12n*p2*q2,e=4n*p2*p*q,f=p2*p2;
   for(const x of [p2,q2,24n*q2,24n*p,24n*p*q2,12n*p2,4n*p2,4n*p2*p,a,b,c,e,f,a-b,a-b+c,a-b+c-e,a-b+c-e+f]){
    const abs=x<0n?-x:x;assert(abs<=(1n<<63n)-1n,"fixture i64 intermediate bound");if(abs>maxIntermediate)maxIntermediate=abs;
   }
   if(a+b+c-e+f!==n)mutation++;
   pairs++;
  }
 }
 assert(pairs===8384&&strict===8256&&mutation===8256,"nonvacuity or mutation count");
 return {scope:"BOUNDED_RATIONAL_MODEL_ONLY",pairs,strictDecay:strict,wrongSignDetected:mutation,maxIntermediate:maxIntermediate.toString()};
}
console.log(JSON.stringify(verifyRationalDomain()));
