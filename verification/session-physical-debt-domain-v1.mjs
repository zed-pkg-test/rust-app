// MODEL_ONLY. Exact transcript and actual formula mutation replay.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
const model=readFileSync(new URL('./session-physical-debt-domain-v1.smt2',import.meta.url),'utf8');
const expected=[...Array(12).fill('unsat'),...Array(10).fill('sat')];
function decode(r) {
  assert.ok(!r.error&&!r.signal&&r.status===0&&r.stderr==='','solver process failed');
  assert.ok(typeof r.stdout==='string'&&r.stdout.endsWith('\n'),'malformed transcript');
  const rows=r.stdout.slice(0,-1).split('\n');
  assert.equal(rows.length,expected.length);
  assert.ok(rows.every(x=>x==='sat'||x==='unsat'),'invalid solver token');
  return rows;
}
function solve(s){return decode(spawnSync('z3',['-in','-smt2'],{input:s,encoding:'utf8',timeout:60000,maxBuffer:65536}));}
assert.deepEqual(solve(model),expected);
const good={status:0,signal:null,stderr:'',stdout:expected.join('\n')+'\n'};
for(const patch of [{status:1},{signal:'SIGTERM'},{error:Error('timeout')},{stderr:'unexpected'},{stdout:good.stdout.replace('unsat','unknown')},{stdout:good.stdout+'sat\n'},{stdout:good.stdout.trimEnd()}])assert.throws(()=>decode({...good,...patch}));
const mutants=[
 ['loan-domain','(and (= kind 0) (= e epoch) (= q lseq))','(and (= e epoch) (= q lseq))',2],
 ['loan-epoch','(and (= kind 0) (= e epoch) (= q lseq))','(and (= kind 0) (= q lseq))',2],
 ['loan-sequence','(and (= kind 0) (= e epoch) (= q lseq))','(and (= kind 0) (= e epoch))',2],
 ['request-domain','(and (= kind 1) (= e epoch) (= q rseq))','(and (= e epoch) (= q rseq))',3],
 ['request-epoch','(and (= kind 1) (= e epoch) (= q rseq))','(and (= kind 1) (= q rseq))',3],
 ['request-sequence','(and (= kind 1) (= e epoch) (= q rseq))','(and (= kind 1) (= e epoch))',3],
 ['admit-with-loan','(= op 2) (= p 0) (not loan)','(= op 2) (= p 0)',4],
 ['refund-on-cancel','(ite (or reply ack) false debt)','(ite (or reply ack cancel) false debt)',5],
 ['close-with-loan','(= op 7) (= p 0) (not loan)','(= op 7) (= p 0)',7],
 ['loan-wrap','(not loan) (distinct lseq max64)','(not loan)',8],
 ['request-wrap','(not loan) (distinct rseq max64)','(not loan)',9],
 ['epoch-wrap','(or (= p 4) (= p 5)) (distinct epoch max64)','(or (= p 4) (= p 5))',10]
];
for(const [name,old,replacement,i] of mutants){
  assert.equal(model.split(old).length,2,'nonunique mutation '+name);
  assert.equal(expected[i],'unsat');
  assert.equal(solve(model.replace(old,replacement))[i],'sat','surviving mutation '+name);
  console.log('MUTATION_COUNTEREXAMPLE',name,i+1);
}
console.log('SESSION_PHYSICAL_DEBT_DOMAIN_PASS model_only=true obligations=12 witnesses=10 mutants=12 transcript_controls=7');
