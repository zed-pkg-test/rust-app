from pathlib import Path
import os, resource, signal, subprocess, sys, tempfile
resource.setrlimit(resource.RLIMIT_CORE,(0,0))
header=Path(sys.argv[1]).read_text()
test=Path(sys.argv[2]).read_bytes()
def run(src,flags):
    with tempfile.TemporaryDirectory() as tmp:
        d=Path(tmp); (d/'MultiPoolReservationLedgerV1.hpp').write_text(src); (d/'test.cpp').write_bytes(test)
        exe=d/'test'
        subprocess.run([os.environ.get('CXX','g++'),'-std=c++20','-Wall','-Wextra','-Werror','-pthread',*flags,str(d/'test.cpp'),'-o',str(exe)],check=True,timeout=60)
        return subprocess.run([str(exe)],capture_output=True,text=True,timeout=60)
expected=None
for mode,flags in [('O0',['-O0']),('O2',['-O2']),('san',['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-fno-pie','-no-pie'])]:
    r=run(header,flags)
    assert r.returncode==0 and not r.stderr,(mode,r.returncode,r.stderr)
    assert r.stdout.startswith('CROSS_POOL_NATIVE_PASS cases=64000 '),r.stdout
    if expected is None: expected=r.stdout
    assert r.stdout==expected
    print(mode,r.stdout.strip(),flush=True)
for name,old,new in [
    ('omit-third-capacity','if (*request[i] > cap_[i] - used_[i]) return std::nullopt;','if (i != 2 && *request[i] > cap_[i] - used_[i]) return std::nullopt;'),
    ('empty-admit','if (!selected) return std::nullopt;','if (!selected && false) return std::nullopt;'),
    ('reject-zero','selected = true;','selected = selected || *request[i] != 0;'),
    ('phantom-charge','request[i].value_or(0)','request[i].value_or(1)'),
    ('occupied-slot','if (e.active || e.generation ==','if (e.generation =='),
    ('partial-debit','if (*request[i] > cap_[i] - used_[i]) return std::nullopt;','if (*request[i] > cap_[i] - used_[i]) { ++used_[0]; return std::nullopt; }')]:
    assert header.count(old)==1,name
    r=run(header.replace(old,new),['-O2'])
    assert r.returncode==-signal.SIGABRT,(name,r.returncode,r.stdout,r.stderr)
    print('CROSS_POOL_NATIVE_MUTANT_DETECTED',name,flush=True)
print('CROSS_POOL_NATIVE_MATRIX_PASS modes=3 cases=192000 mutants=6',flush=True)
