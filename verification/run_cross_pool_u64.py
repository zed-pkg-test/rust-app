from pathlib import Path
import subprocess, sys, tempfile

source = Path(sys.argv[1]).read_text()
test = Path(sys.argv[2]).read_bytes()
expected = 'JAVA_CROSS_POOL_PASS cases=64000 accepted=10136 denied=53864 zero_admissions=3584'


def run(src, mode):
    with tempfile.TemporaryDirectory() as temp:
        d = Path(temp)
        (d/'MultiPoolReservationLedgerV1.java').write_text(src)
        (d/'CrossPoolU64Parity.java').write_bytes(test)
        subprocess.run(['javac', '-Xlint:all', '-Werror', '-d', str(d), str(d/'MultiPoolReservationLedgerV1.java'), str(d/'CrossPoolU64Parity.java')], check=True, timeout=60)
        return subprocess.run(['java', *mode, '-cp', str(d), 'CrossPoolU64Parity'], capture_output=True, text=True, timeout=60)


for mode in ([], ['-Xint']):
    r = run(source, mode)
    assert r.returncode == 0 and not r.stderr and r.stdout.strip() == expected, (mode,r)
    print(mode, r.stdout.strip(), flush=True)
for name, old, new in [
    ('omit-third-capacity', 'if (Long.compareUnsigned(amount, caps[p] - used[p]) > 0) return 0;', 'if (p != 2 && Long.compareUnsigned(amount, caps[p] - used[p]) > 0) return 0;'),
    ('empty-admit', 'if (!any) return 0;', 'if (!any && false) return 0;'),
    ('reject-zero', 'any |= chosen;', 'any |= chosen && amount != 0;'),
    ('phantom-charge', 'long amount = chosen ? amounts[p] : 0;', 'long amount = amounts[p];'),
    ('occupied-slot', 'if (tokens[s] != 0) continue;', 'if (tokens[s] != 0 && false) continue;'),
    ('partial-debit', 'if (Long.compareUnsigned(amount, caps[p] - used[p]) > 0) return 0;', 'if (Long.compareUnsigned(amount, caps[p] - used[p]) > 0) { ++used[0]; return 0; }')]:
    assert source.count(old)==1,name
    r=run(source.replace(old,new),[])
    assert r.returncode!=0 and 'java.lang.AssertionError: cross-pool parity' in r.stderr,(name,r)
    print('JAVA_CROSS_POOL_MUTANT_DETECTED',name,flush=True)
print('JAVA_CROSS_POOL_MATRIX_PASS modes=2 cases=128000 mutants=6',flush=True)
