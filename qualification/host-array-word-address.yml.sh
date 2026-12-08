set -euo pipefail
test "$(git rev-parse HEAD)" = "$EXPECTED"
git log -1 --format='SOURCE_HEAD_TREE %H %T'
test "$(git hash-object formal/HostArrayWordAddress.smt2)" = af9fb4915681d03df4ce51e032252bdc2499208a
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends z3
z3 --version
python3 - <<'PY'
import subprocess
from pathlib import Path
s=Path('formal/HostArrayWordAddress.smt2').read_text()
def solve(s):
    p=subprocess.run(['z3','-in','-smt2'],input=s,text=True,capture_output=True,timeout=60,check=True)
    r=p.stdout.splitlines()
    assert not p.stderr and len(r)==12 and all(x in ('sat','unsat') for x in r),(r,p.stderr)
    return r
assert solve(s)==['unsat']*8+['sat']*4
mutants=[
    ('pointer-wrap','(bvule ptr #xffffffffffffff08)','true',8),
    ('negative-index','(and (not (bvslt idx zero)) (bvslt idx len))','(bvslt idx len)',2),
    ('copy-alias','(bvadd used j))','(bvadd base j))',5),
    ('append-overflow','(or (bvult len cap) (and (= len cap) (bvult cap (_ bv16 64))))','(bvule len cap)',7),
    ('bad-stride','(bvmul cell (_ bv8 64))','(bvmul cell (_ bv16 64))',1)]
for name,old,new,q in mutants:
    assert s.count(old)==1,name
    assert solve(s.replace(old,new))[q-1]=='sat',name
    print('HOST_ARRAY_ADDRESS_MUTANT',name,q)
print('HOST_ARRAY_ADDRESS_PASS unsat=8 sat=4 mutants=5')
PY
git diff --exit-code HEAD --
