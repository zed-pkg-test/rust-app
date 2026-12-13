import { ProtocolSessionLedgerV1 as Ledger } from '../src/protocol-session-ledger-v1.mjs';
function check(ok, message = 'ledger invariant') { if (!ok) throw Error(message); }
const graph = [{from:'Start',request:'go',to:'End',reply:'Ack'}];
const make = (limit=8n,cap=2,g=graph) => new Ledger('Start','End',cap,limit,g);
const table = {
  prepared: {admit:['admitted',true],cancel:['gone','NOT_ADMITTED']},
  admitted: {commit:['committed',true],cancel:['gone','OUTCOME_UNKNOWN']},
  committed: {reply:['terminal','End'],cancel:['gone','COMMITTED']},
  terminal: {complete:['gone',true]}, gone: {}
};
const denied = op => op==='cancel'?'REJECTED':op==='reply'||op==='wrong'?null:false;
function sample(a,b,choices) {
  const l=make(), handles=[null,null], pending=[null,null], phases=[a,b];
  for(let i=0;i<2;i++){
    const h=l.open();check(h);pending[i]=l.prepare(h,'go');check(pending[i]);
    if(phases[i]!=='prepared')check(l.admit(pending[i]));
    if(phases[i]==='committed')check(l.commit(pending[i]));
  }
  function call(op,i){
    if(op==='restart'){check(l.restart());phases.fill('gone');return;}
    const transition=table[phases[i]][op];
    const expected=transition?transition[1]:denied(op);
    const p=pending[i];let actual;
    switch(op){
      case 'admit':actual=l.admit(p);break;
      case 'commit':actual=l.commit(p);break;
      case 'cancel':actual=l.cancel_outcome(p);break;
      case 'reply':case 'wrong':{
        const h=l.reply(p,op==='reply'?'Ack':'Wrong');
        if(h){check(handles[i]===null);handles[i]=h;}
        actual=h?h.state:null;break;
      }
      case 'complete':actual=l.complete(handles[i]);break;
      default:throw Error('unknown test op');
    }
    check(actual===expected,JSON.stringify({op,i,phase:phases[i],actual,expected}));
    if(transition)phases[i]=transition[0];
  }
  const operations=['admit','commit','reply','wrong','cancel'];
  for(const x of choices) x===10?call('restart',0):call(operations[x%5],Math.floor(x/5));
  for(let i=0;i<2;i++)for(const op of ['admit','commit','wrong','reply','cancel','complete','complete'])call(op,i);
  const h=l.open(),k=l.open();check(h&&k&&!l.open()&&l.abort(h)&&l.abort(k));
}
let histories=0;
for(const a of ['prepared','admitted','committed'])for(const b of ['prepared','admitted','committed'])
  for(let x=0;x<11;x++)for(let y=0;y<11;y++)for(let z=0;z<11;z++){sample(a,b,[x,y,z]);histories++;}
check(histories===11979);
let boundaries=0;
for(const limit of [1n,2n,3n,4n]){
  const loop=make(limit,1,[{from:'Start',request:'read',to:'Start',reply:'Ack'}]);
  let h=loop.open();check(h);
  for(let i=0n;i<limit;i++){
    const p=loop.prepare(h,'read');check(p&&loop.admit(p)&&loop.commit(p));
    check(!loop.abort(h)&&!loop.prepare(h,'read')&&!loop.reply(p,'Wrong'));
    h=loop.reply(p,'Ack');check(h&&!loop.cancel(p)&&!loop.reply(p,'Ack'));
  }
  check(!loop.prepare(h,'bad')&&!loop.open());check(!loop.prepare(h,'read')&&!loop.abort(h));
  if(limit>1n){const fresh=loop.open();check(fresh&&loop.abort(fresh));}
  for(let g=1n;g<limit;g++)check(loop.restart());
  check(!loop.restart()&&!loop.restart()&&!loop.open());boundaries++;
  const issue=make(limit,1);
  for(let i=0n;i<limit;i++){const x=issue.open();check(x&&issue.abort(x));}
  check(!issue.open());boundaries++;
}
const l=make(2n,1), foreign=make(2n,1);
const h=l.open(), f=foreign.open();check(h&&f&&h.session===f.session);
check(!l.prepare(f,'go')&&!l.prepare({...h},'go')&&!l.abort(f)&&!l.complete(h));
const p=l.prepare(h,'go');check(p&&!l.admit({...p})&&!foreign.admit(p));
check(l.restart());const next=l.open();check(next&&next.session===h.session&&next.generation!==h.generation);
const q=l.prepare(next,'go');check(q&&!l.admit(p)&&!l.commit(p)&&!l.reply(p,'Ack')&&!l.cancel(p));
check(l.admit(q)&&l.commit(q));const end=l.reply(q,'Ack');
check(end&&l.complete(end)&&!l.complete(end)&&!l.cancel(q));check(!l.restart()&&!l.open());boundaries++;
let rejected=0;
for(const limit of [0n,1n<<64n,1,NaN,'1',null]){
  try{make(limit);throw Error('accepted invalid bound');}catch(e){if(!(e instanceof TypeError))throw e;rejected++;}
}
for(const g of [[...graph,...graph],[{...graph[0],from:'End'}],[{...graph[0],reply:''}]]){
  try{make(2n,1,g);throw Error('accepted invalid graph');}catch(e){if(!(e instanceof TypeError))throw e;rejected++;}
}
let coercions=0;
const hostile={ [Symbol.toPrimitive](){coercions++;throw Error('coercion');},get state(){coercions++;throw Error('read');} };
const clean=make(), owner=clean.open();
check(!clean.prepare(hostile,'go')&&!clean.prepare(owner,hostile)&&!clean.admit(hostile)&&!clean.complete(hostile));
const ticket=clean.prepare(owner,'go');check(ticket&&clean.admit(ticket)&&clean.commit(ticket)&&!clean.reply(ticket,hostile)&&coercions===0);
check(clean.cancel_outcome(ticket)==='COMMITTED');boundaries++;
console.log('PASS JS serialized histories='+histories+' boundary='+boundaries+' invalid='+rejected+' HOST_ONLY');
