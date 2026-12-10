from pathlib import Path
import os, resource, signal, subprocess, sys, tempfile
resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
root=Path(sys.argv[1]); test=Path(sys.argv[2]).resolve()
ledger=(root/'MultiPoolReservationLedgerV1.hpp').read_text()
scope=(root/'MultiPoolScopedAllocationV1.hpp').read_text()
release='for (auto& p : ptrs_) if (p) backing_.release(std::exchange(p, nullptr));'
refund='if (!ledger_.acknowledge_reclaim(*receipt_)) std::terminate();'
old=release+'\n        // The ledger is debited until every allocation has been relinquished.\n        '+refund
mutants=[('early-refund','scope',old,refund+'\n        '+release),
         ('skip-second-release','scope',release,'if (ptrs_[0]) backing_.release(std::exchange(ptrs_[0], nullptr));'),
         ('omit-second-capacity','ledger','if (*request[i] > cap_[i] - used_[i]) return std::nullopt;','if (i == 0 && *request[i] > cap_[i] - used_[i]) return std::nullopt;')]
def run(l,s,flags):
    with tempfile.TemporaryDirectory() as tmp:
        d=Path(tmp); (d/'MultiPoolReservationLedgerV1.hpp').write_text(l); (d/'MultiPoolScopedAllocationV1.hpp').write_text(s)
        exe=d/'test'; (d/'test.cpp').write_bytes(test.read_bytes())
        subprocess.run([os.environ.get('CXX','g++'),'-std=c++20','-Wall','-Wextra','-Werror','-pthread',*flags,'-I',str(d),str(d/'test.cpp'),'-o',str(exe)],check=True,timeout=60)
        return subprocess.run([str(exe)],capture_output=True,text=True,timeout=30)
expected='CONCURRENT_SCOPE_PASS rounds=256 release_callbacks=768 denial_probes=1024'
for mode,flags in [('O0',['-O0']),('O2',['-O2']),('san',['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-fno-pie','-no-pie'])]:
    r=run(ledger,scope,flags)
    assert r.returncode==0 and not r.stderr and r.stdout.strip()==expected,(mode,r.returncode,r.stdout,r.stderr)
    print(mode,r.stdout.strip(),flush=True)
for name,which,old,new in mutants:
    src=scope if which=='scope' else ledger
    assert src.count(old)==1,name
    r=run(ledger if which=='scope' else src.replace(old,new),scope if which=='ledger' else src.replace(old,new),['-O2'])
    assert r.returncode==-signal.SIGABRT,(name,r.returncode,r.stdout,r.stderr)
    print('CONCURRENT_SCOPE_MUTANT_DETECTED',name,flush=True)
print('CONCURRENT_SCOPE_MATRIX_PASS modes=3 rounds=768 mutants=3',flush=True)
