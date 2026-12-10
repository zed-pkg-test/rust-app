from pathlib import Path
import os, resource, signal, subprocess, sys, tempfile
resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
header = Path(sys.argv[1]).read_text()
test = Path(sys.argv[2]).resolve()
anchor = 'e.generation == std::numeric_limits<std::uint64_t>::max()'
assert header.count(anchor) == 1
bounded = header.replace(anchor, 'e.generation == 3')
expected = 'TWO_SLOT_NATIVE_PASS histories=262144 steps=1572864 reserves=366015 refunds=115056 rejected_or_absent=1091793 foreign_denials=1572864 retired_observations=8497'
def run(src, flags):
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        (d / 'MultiPoolReservationLedgerV1.hpp').write_text(src)
        exe = d / 'test'
        subprocess.run([os.environ.get('CXX','g++'), '-std=c++20', '-Wall', '-Wextra', '-Werror', '-pthread', *flags, '-I', str(d), str(test), '-o', str(exe)], check=True, timeout=60)
        return subprocess.run([str(exe)], capture_output=True, text=True, timeout=60)
for mode, flags in [('O0',['-O0']), ('O2',['-O2']), ('san',['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-fno-pie','-no-pie'])]:
    r = run(bounded, flags)
    assert r.returncode == 0 and not r.stderr and r.stdout.strip() == expected, (mode,r.returncode,r.stdout,r.stderr)
    print(mode, r.stdout.strip(), flush=True)
for name, old, new in [
    ('retired-reuse','e.active || e.generation == 3','e.active'),
    ('stale-receipt','if (!e.active || e.generation != r.generation_) return false;','if (!e.active) return false;'),
    ('wrong-owner','r.owner_ != this || r.slot_ >= Slots','r.slot_ >= Slots'),
    ('second-capacity','if (*request[i] > cap_[i] - used_[i]) return std::nullopt;','if (i == 0 && *request[i] > cap_[i] - used_[i]) return std::nullopt;'),
    ('lost-generation','++e.generation;','(void)e.generation;')]:
    assert bounded.count(old) == 1, name
    r = run(bounded.replace(old,new), ['-O2'])
    assert r.returncode == -signal.SIGABRT, (name,r.returncode,r.stdout,r.stderr)
    print('TWO_SLOT_NATIVE_MUTANT_DETECTED',name,flush=True)
print('TWO_SLOT_NATIVE_MATRIX_PASS modes=3 mutants=5',flush=True)
