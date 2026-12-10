// Abstract bounded settlement lifecycle, complementary to #1192.
// Assumes atomic durable sender/receiver updates and trusted local event identities.
// A restart loses only volatile receipt visibility. Receiver tombstones are retained for the fixed two-item bound.
// Existence of completion paths is not fairness, actual storage durability, or runtime refinement.
function verifySettlementLifecycle(mutation = 'none') {
  // Trusted in-memory abstract model; no wire parser, network, or actual persistence.
  // Per item: sender phase (0=new,1=reserved,2=receipt persisted,3=retired),
  // receiver commit bit, observable receipt bit, effect count. Credit is independent.
  const summarize = (capacity) => {
    const initial = { items: [[0,0,0,0],[0,0,0,0]], credit: 0 };
    const key = s => JSON.stringify(s);
    const states = [initial], index = new Map([[key(initial),0]]), reverse = [[]];
    const coverage = Object.create(null);
    let edges=0, terminal=0, lostAfterCommit=0, recovery=0;
    const assert = (v,m) => {if(!v) throw Error(m);};
    const check = s => {
      assert(s.credit >= 0 && s.credit <= capacity,"capacity");
      assert(s.credit === s.items.filter(x => x[0]===1 || x[0]===2).length,"credit conservation");
      for (const [phase,committed,visible,effects] of s.items) {
        assert(effects===committed,"effect conservation");
        assert(!visible || committed===1,"receipt requires commit");
        assert(phase<2 || committed===1,"durable settlement requires commit");
        assert(phase!==0 || (!committed&&!visible&&!effects),"no work before reserve");
        assert(phase!==3 || !visible,"retired receipt not retained in transit");
      }
    };
    const add = (s,from,name,mutate) => {
      const next=JSON.parse(JSON.stringify(s)); mutate(next);check(next);
      for(let i=0;i<2;i++) {
        assert(next.items[i][0]>=s.items[i][0],"sender phase regression");
        assert(next.items[i][1]>=s.items[i][1],"receiver commit regression");
      }
      const k=key(next);
      if(k===key(s)) return;
      let to=index.get(k);
      if(to===undefined){to=states.length;index.set(k,to);states.push(next);reverse.push([]);}
      reverse[to].push(from);edges++;coverage[name]=(coverage[name]||0)+1;
    };
    for(let from=0;from<states.length;from++){
      const s=states[from];check(s);
      if(s.items.every(x=>x[0]===3)) terminal++;
      for(let i=0;i<2;i++){
        const [p,c,v]=s.items[i];
        if(p===0 && s.credit<capacity) add(s,from,"reserve",n=>{n.items[i][0]=1;n.credit++;});
        if(p===1 && (!c || mutation==='duplicate-effect')) add(s,from,"commit",n=>{n.items[i][1]=1;n.items[i][3]++;});
        if(p===1 && (c || mutation==='early-receipt') && !v && mutation!=='no-recovery') {
          recovery++;
          add(s,from,"receipt",n=>{n.items[i][2]=1;});
        }
        if(p===1 && v) {
          lostAfterCommit++;
          add(s,from,"drop",n=>{n.items[i][2]=0;});
          add(s,from,"persist_receipt",n=>{n.items[i][0]=2;n.items[i][2]=0;if(mutation==='early-credit-release')n.credit--;});
        }
        if(p===2 || (mutation==='early-retirement' && p===1)) add(s,from,"retire",n=>{n.items[i][0]=3;n.credit--;});
      }
      if(s.items.some(x=>x[2])) add(s,from,"restart",n=>{for(const x of n.items){x[2]=0;if(mutation==='forget-commit')x[1]=0;}});
    }
    const canFinish=new Set(), queue=[];
    for(let i=0;i<states.length;i++) if(states[i].items.every(x=>x[0]===3)){canFinish.add(i);queue.push(i);}
    for(let i=0;i<queue.length;i++) for(const p of reverse[queue[i]]) if(!canFinish.has(p)){canFinish.add(p);queue.push(p);}
    assert(canFinish.size===states.length,"reachable state with no completion path");
    assert(terminal>0 && lostAfterCommit>0 && recovery>0,"vacuous completion coverage");
    for(const op of ["reserve","commit","receipt","drop","persist_receipt","retire","restart"]) assert(coverage[op]>0,"missing "+op);
    return {capacity,states:states.length,edges,terminal,completionReachable:canFinish.size,lostAfterCommit,recovery,coverage};
  };
  return [summarize(1),summarize(2)];
}
const baseline = verifySettlementLifecycle();
const expected = {
  'duplicate-effect': 'effect conservation',
  'early-receipt': 'receipt requires commit',
  'early-retirement': 'durable settlement requires commit',
  'early-credit-release': 'credit conservation',
  'no-recovery': 'reachable state with no completion path',
  'forget-commit': 'effect conservation'
};
const detected = {};
for (const [mutation,reason] of Object.entries(expected)) {
  try { verifySettlementLifecycle(mutation); }
  catch (error) {
    if (error.message !== reason) throw error;
    detected[mutation] = reason;
    continue;
  }
  throw new Error("undetected mutation: "+mutation);
}
console.log(JSON.stringify({baseline,detected},null,2));
