// Bounded abstract nonrollbackable external anchor, single writer, trusted
// exact state identity (digest represented by a small token), no real TPM,
// remote anchor, SQLite durability, key custody, or production Raft proof.
// Intent before disk write; only finalized matching state may issue authority.
import assert from 'node:assert/strict';
const max=3,initial={anchor:0,pending:0,disk:0,emitted:0};
const key=s=>JSON.stringify(s);
function steps(s,mode){
 const out=[],add=(name,patch)=>out.push([name,{...s,...patch}]);
 const matched=s.pending===0&&s.disk===s.anchor;
 if(matched&&s.anchor<max)add('reserve',{pending:s.anchor+1});
 if(s.pending&&s.disk===s.anchor)add('persist',{disk:s.pending});
 if(s.pending&&s.disk===s.pending)add('finalize',{anchor:s.pending,pending:0});
 // Copies of old durable databases can be restored; anchor cannot roll back.
 for(let i=0;i<=Math.max(s.anchor,s.pending);i++)if(i!==s.disk)add('restore',{disk:i});
 if(matched||(mode==='pending_issues'&&s.pending&&s.disk===s.anchor)||(mode==='ignore_anchor'&&s.pending===0)||(mode==='early_issue'&&s.pending&&s.disk===s.pending)){
  add('issue',{emitted:s.disk});
 }
 return out;
}
function explore(mode){
 const states=[initial],seen=new Set([key(initial)]),parents=new Map();let edges=0,issued=0,denied=0;
 for(let i=0;i<states.length;i++){
  const s=states[i],next=steps(s,mode);
  if(!next.some(([a])=>a==='issue'))denied++;
  for(const [a,t] of next){
   edges++;
   if(a==='issue'){
    issued++;
    if(s.pending!==0||s.disk!==s.anchor||t.emitted<s.emitted){
     const trace=[{a,s,t}];let k=key(s);
     while(parents.has(k)){const p=parents.get(k);trace.unshift(p);k=key(p.s)}
     return {violation:trace,states:states.length,edges,issued,denied};
    }
   }
   const k=key(t);
   if(!seen.has(k)){seen.add(k);states.push(t);parents.set(k,{a,s,t})}
  }
 }
 return {states:states.length,edges,issued,denied};
}
const correct=explore('correct');assert(!correct.violation);assert(correct.issued>0&&correct.denied>0);
const mutants={};
for(const m of ['pending_issues','ignore_anchor','early_issue']){const x=explore(m);assert(x.violation,m);mutants[m]=x.violation}
console.log(JSON.stringify({correct,mutants},null,2));
console.log('THEATRE_VOTER_RESTORE_ANCHOR_PASS mutants=3 guest_atto=0');
