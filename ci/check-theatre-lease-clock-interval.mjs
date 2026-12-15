import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
const model=fileURLToPath(new URL('../formal/theatre-lease-clock-interval.smt2',import.meta.url));
const expected=[
  "grant_future_and_bounded unsat",
  "unsat",
  "use_cannot_be_expired unsat",
  "unsat",
  "expire_cannot_be_early unsat",
  "unsat",
  "disjoint_clock_intervals_no_overlap unsat",
  "unsat",
  "persisted_floor_clamp_safe unsat",
  "unsat",
  "missing_authority_denies_grant_and_use unsat",
  "unsat",
  "prepared_survives_expiry unsat",
  "unsat",
  "max_ttl_grant_reachable sat",
  "sat",
  "uncertainty_denies_use_and_expiry sat",
  "sat",
  "mutant_lower_bound_use sat",
  "sat",
  "mutant_upper_bound_expiry sat",
  "sat",
  "mutant_upper_based_ttl sat",
  "sat",
  "mutant_unchecked_add_wrap sat",
  "sat",
  "mutant_persisted_floor_as_upper sat",
  "sat",
  "mutant_minority_expiry sat",
  "sat",
  "mutant_timeout_retires_prepared sat",
  "sat"
];
const result=spawnSync('z3',['-smt2',model],{encoding:'utf8',timeout:30000});
assert.ifError(result.error);assert.equal(result.status,0,result.stderr);assert.equal(result.stderr.trim(),'');
assert.deepEqual(result.stdout.trim().split(/\r?\n/),expected);
console.log('THEATRE_LEASE_CLOCK_SMT_PASS unsat=7 sat=9 mutants=7 width=64 guest_atto=0');
