import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
const source=fileURLToPath(new URL('../formal/theatre-raft-prefix-guards.smt2',import.meta.url));
const run=spawnSync('z3',['-smt2',source],{encoding:'utf8',timeout:30000});
assert.ifError(run.error);assert.equal(run.status,0,run.stderr);assert.equal(run.stderr.trim(),'');
assert.deepEqual(run.stdout.trim().split(/\s+/),[...Array(5).fill('unsat'),...Array(5).fill('sat')]);
console.log('THEATRE_RAFT_GUARDS_SMT_PASS obligations=5 counterexamples=5 index_width=64 guest_atto=0');
