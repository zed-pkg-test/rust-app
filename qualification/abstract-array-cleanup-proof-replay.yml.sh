set -euo pipefail
test "$(git rev-parse HEAD)" = "$EXPECTED"
git log -1 --format='SOURCE_HEAD_TREE %H %T'
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends z3
z3 --version
python3 - <<'PY'
from pathlib import Path
import subprocess
cases = [
  ("cleanup-ordinal-transition-v1.smt2", "5691a79f5d729b0e67c54e41d128dfb316c123a0", 6, 4, [
    ("init-noop", "(bvor (p count) (bvshl one count))", "(p count)", 1),
    ("drop-low", "(bvand (p count) (bvnot (bvshl one (bvsub count one))))", "(bvand (p count) (bvnot one))", 2)]),
  ("growing-array-frame-layout-v1.smt2", "be9a243a8d2b048f1f6f87d47ac8632ae5427225", 8, 6, [
    ("wrong-base", "(define-fun base () (_ BitVec 64) (bvsub cap one))", "(define-fun base () (_ BitVec 64) cap)", 1),
    ("wrong-charge", "(define-fun bytes () (_ BitVec 64) (bvmul end eight))", "(define-fun bytes () (_ BitVec 64) end)", 7)]),
  ("growing-array-copy-invariant-v1.smt2", "c67bab96a356823b614e5ab04e9f1421313191bb", 7, 5, [
    ("omit-destination", "(store (store mem (+ new j) (select mem (+ old j))) (+ old j) zero)", "(store mem (+ old j) zero)", 2),
    ("omit-clear", "(store (store mem (+ new j) (select mem (+ old j))) (+ old j) zero)", "(store mem (+ new j) (select mem (+ old j)))", 2),
    ("clear-first", "(store (store mem (+ new j) (select mem (+ old j))) (+ old j) zero)", "(store (store mem (+ old j) zero) (+ new j) zero)", 2),
    ("clobber-last", "(store mem (+ new cap) value)", "(store mem (+ new (- cap 1)) value)", 6)]),
]
def solve(model):
    p = subprocess.run(["z3", "-in", "-smt2"], input=model, text=True, capture_output=True, timeout=60, check=True)
    out = p.stdout.splitlines()
    if p.stderr or any(x not in ("sat", "unsat") for x in out):
        raise SystemExit(f"invalid solver output: {p.stderr} {out}")
    return out
for name, sha, u, s, mutations in cases:
    path = Path("formal") / name
    actual = subprocess.run(["git", "hash-object", str(path)], text=True, capture_output=True, check=True).stdout.strip()
    if actual != sha:
        raise SystemExit(f"blob mismatch {path}: {actual}")
    model = path.read_text()
    expected = ["unsat"] * u + ["sat"] * s
    if solve(model) != expected:
        raise SystemExit("baseline mismatch: " + name)
    print(f"ABSTRACT_PROOF_PASS {name} unsat={u} sat={s}")
    for tag, old, new, q in mutations:
        if model.count(old) != 1:
            raise SystemExit("nonunique mutation: " + tag)
        out = solve(model.replace(old, new, 1))
        if len(out) != len(expected) or out[q-1] != "sat":
            raise SystemExit(f"undetected mutation: {tag}: {out}")
        print(f"ABSTRACT_MUTANT_DETECTED {name} {tag} query={q}")
print("ABSTRACT_ARRAY_CLEANUP_PASS baseline=36 unsat=21 sat=15 mutations=8")
PY
git diff --exit-code HEAD --
