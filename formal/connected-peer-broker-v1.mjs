import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
const model=readFileSync('formal/connected-peer-broker-v1.smt2','utf8');
const reg=JSON.parse(readFileSync('contracts/connected-peer-broker-conformance-v1.json','utf8'));
const hash=createHash('sha1').update('blob '+Buffer.byteLength(model)+'\0').update(model).digest('hex');
assert.equal(reg.abstract_model.git_blob_sha,hash);
assert.equal(reg.status,'TARGET_NOT_EXECUTED');
assert.equal(reg.abstract_model.not_backend_evidence,true);
assert.equal(Object.keys(reg.backends).length,12);
assert.ok(Object.values(reg.backends).every(x=>x.status==='not_executed'));
assert.equal(new Set(reg.cases.map(x=>x.id)).size,10);
assert.equal(reg.receipt.zero_step_accepted,false);
assert.equal(reg.receipt.host_model_accepted,false);
assert.equal(reg.receipt.requires_actual_compiled_guest,true);
function solve(s) {
 const r=spawnSync('z3',['-in','-smt2'],{input:s,encoding:'utf8',timeout:30000,maxBuffer:65536});
 assert.ok(!r.error&&!r.signal&&r.status===0&&r.stderr==='');
 assert.ok(r.stdout.endsWith('\n'));
 const rows=r.stdout.trimEnd().split('\n');
 assert.equal(rows.length,5);
 assert.ok(rows.every(x=>x==='sat'||x==='unsat'));
 return rows;
}
const expected=['unsat','unsat','unsat','sat','sat'];
assert.deepEqual(reg.abstract_model.expected_solver_results,expected);
assert.deepEqual(solve(model),expected);
for (const [old,repl,i] of [
 ['verified-boundary (= grant-tenant runtime-tenant)','verified-boundary',0],
 ['(= granted-epoch current-epoch) target-public','target-public',0],
 ['and verified-boundary','and true',0],
 ['peer-public peer-allowed (= target-ip peer-ip)','peer-public peer-allowed',1],
 ['\n       (= target-port peer-port)))','\n       true))',1],
 ['pre peer-public peer-allowed','pre peer-allowed',2],
 ['pre peer-public peer-allowed','pre peer-public',2],
 ['target-public target-allowed','target-allowed',2],
 ['target-public target-allowed','target-public',2],
]) {
 assert.equal(model.split(old).length,2,old);
 assert.equal(solve(model.replace(old,repl))[i],'sat',old);
}
console.log('CONNECTED_PEER_MODEL_PASS obligations=3 witnesses=2 mutants=9 backend_targets=12 cases=10 scope=MODEL_ONLY');
