from pathlib import Path
import os, resource, signal, subprocess, sys, tempfile

resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
header = Path(sys.argv[1]).read_text()
test = Path(sys.argv[2]).resolve()
anchor = 'e.generation == std::numeric_limits<std::uint64_t>::max()'
assert header.count(anchor) == 1
bounded = header.replace(anchor, 'e.generation == RETIREMENT_LIMIT')
mutants = [
    ('reuse-retired', 'e.active || e.generation == RETIREMENT_LIMIT', 'e.active'),
    ('retire-too-early', 'e.generation == RETIREMENT_LIMIT', 'e.generation >= RETIREMENT_LIMIT - 1'),
    ('block-final-refund', 'if (!e.active || e.generation != r.generation_) return false;', 'if (!e.active || e.generation != r.generation_ || e.generation == RETIREMENT_LIMIT - 1) return false;'),
    ('lose-generation-advance', '++e.generation;', '(void)e.generation;'),
    ('accept-stale', 'if (!e.active || e.generation != r.generation_) return false;', 'if (!e.active) return false;'),
]

def execute(src, limit, flags):
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        (d / 'MultiPoolReservationLedgerV1.hpp').write_text(src)
        exe = d / 'test'
        subprocess.run([os.environ.get('CXX', 'g++'), '-std=c++20', '-Wall', '-Wextra', '-Werror', '-pthread', *flags,
                        f'-DRETIREMENT_LIMIT={limit}', '-I', str(d), str(test), '-o', str(exe)], check=True, timeout=60)
        return subprocess.run([str(exe)], capture_output=True, text=True, timeout=15)

for mode, flags in [('O0', ['-O0']), ('O2', ['-O2']), ('san', ['-O1', '-g', '-fsanitize=address,undefined', '-fno-sanitize-recover=all', '-fno-pie', '-no-pie'])]:
    for limit in (2, 3, 4, 8, 16):
        result = execute(bounded, limit, flags)
        assert result.returncode == 0 and not result.stderr, (mode, limit, result.returncode, result.stderr)
        assert result.stdout.startswith(f'RETIREMENT_PASS limit={limit} refunds={2*(limit-1)} stale_denied=')
        print(mode, result.stdout.strip(), flush=True)
for name, old, new in mutants:
    assert bounded.count(old) == 1, name
    result = execute(bounded.replace(old, new), 4, ['-O2'])
    assert result.returncode == -signal.SIGABRT, (name, result.returncode, result.stdout, result.stderr)
    print('RETIREMENT_MUTANT_DETECTED', name, flush=True)
print('RETIREMENT_MATRIX_PASS modes=3 limits=5 mutants=5', flush=True)
