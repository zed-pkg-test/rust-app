import assert from 'node:assert/strict';

// Reference only: unsigned magnitude division with an explicit quotient bit.
// The solver proves the single-step invariant; this loop supplies the induction.
function magnitudeDivision(x, m, width) {
  let q = 0n, r = 0n;
  for (let i = width - 1; i >= 0; --i) {
    const t = (r << 1n) | ((x >> BigInt(i)) & 1n);
    const take = t >= m;
    r = take ? t - m : t;
    q = (q << 1n) | BigInt(take);
    assert(r >= 0n && r < m);
  }
  return [q, r];
}
const mag = x => x < 0n ? -x : x;
function check(a, d, width) {
  if (d === 0n) return false;
  const x = mag(a), m = mag(d);
  const [q, u] = magnitudeDivision(x, m, width);
  assert.equal(q * m + u, x);
  assert.equal(q, x / m);
  assert.equal(u, x % m);
  const r = a < 0n ? -u : u;
  assert.equal(r, a % d);
  const n = r < 0n ? (d < 0n ? r - d : r + d) : r;
  assert.equal(n, ((a % m) + m) % m);
  return true;
}
let reduced = 0, excluded = 0, full = 0, fullExcluded = 0;
for (let a = -128n; a < 128n; ++a) for (let d = -128n; d < 128n; ++d)
  check(a, d, 8) ? ++reduced : ++excluded;
const min = -(1n << 63n), max = (1n << 63n) - 1n;
const edges = [min,min+1n,-(1n<<62n),-3n,-2n,-1n,0n,1n,2n,3n,1n<<62n,max-1n,max];
for (const a of edges) for (const d of edges) check(a,d,64) ? ++full : ++fullExcluded;
let rng = 0x2abf31c9b0041a9dn;
const mask = (1n << 64n) - 1n;
function next() {
  rng ^= (rng << 13n) & mask; rng ^= rng >> 7n; rng ^= (rng << 17n) & mask;
  return BigInt.asIntN(64, rng);
}
for (let i = 0; i < 100000; ++i) check(next(),next(),64) ? ++full : ++fullExcluded;
let steps = 0, strict = 0, subtract = 0, dropped = 0;
for (let m = 1n; m <= 128n; ++m) for (let r = 0n; r < m; ++r) for (const b of [0n,1n]) {
  const t = 2n*r+b, n = t>=m?t-m:t;
  assert(n>=0n && n<m);
  if ((t>m?t-m:t)!==n) ++strict;
  if (t-m!==n) ++subtract;
  const noBit = 2n*r;
  if ((noBit>=m?noBit-m:noBit)!==n) ++dropped;
  ++steps;
}
assert.equal(reduced,65280); assert.equal(excluded,256);
assert.equal(full,100156); assert.equal(fullExcluded,13);
assert.equal(steps,16512); assert(strict>0 && subtract>0 && dropped>0);
console.log(`RESTORING_REFERENCE_PASS reduced=${reduced} excluded=${excluded} full=${full} fullExcluded=${fullExcluded} steps=${steps} strict=${strict} subtract=${subtract} dropped=${dropped}`);
