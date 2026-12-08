set -euo pipefail
test "$(git rev-parse HEAD)" = "$EXPECTED"
git log -1 --format='SOURCE_HEAD_TREE %H %T'
test "$(git hash-object formal/HostArrayGrowthAdmission.smt2)" = a9086fb85ffeb77cb9ff6ae134b6a3de6e423459
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends z3
z3 --version
python3 - <<'PY'
from pathlib import Path
import subprocess
s=Path('formal/HostArrayGrowthAdmission.smt2').read_text()
def solve(src):
    r=subprocess.run(['z3','-in','-smt2'],input=src,text=True,capture_output=True,timeout=60,check=True)
    out=r.stdout.splitlines()
    if r.stderr or len(out)!=13 or any(x not in ('sat','unsat') for x in out):
        raise SystemExit('invalid solver transcript: '+repr(out))
    return out
assert solve(s)==['unsat']*8+['sat']*5
mutants=[
    ('omit-budget','(and (< cap 16) (<= end 31) (<= (* 8 end) budget))','(and (< cap 16) (<= end 31))',1),
    ('omit-cap','(and (< cap 16) (<= end 31) (<= (* 8 end) budget))','true',6),
    ('wrong-base','(ite grow used base)','base',8),
    ('wrong-used','(ite grow end used)','used',2),
    ('missing-length','(ite admit (+ len 1) len)','len',7)]
for name,old,new,q in mutants:
    assert s.count(old)==1 and solve(s.replace(old,new))[q-1]=='sat',name
    print('HOST_ARRAY_GROWTH_MUTANT',name,q)
print('HOST_ARRAY_GROWTH_PASS unsat=8 sat=5 mutants=5')
PY
git diff --exit-code HEAD --
