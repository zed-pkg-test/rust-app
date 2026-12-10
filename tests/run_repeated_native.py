from pathlib import Path
import os, resource, signal, subprocess, sys, tempfile
resource.setrlimit(resource.RLIMIT_CORE,(0,0))
root=Path(sys.argv[1]); test=Path(sys.argv[2]).resolve()
ledger=(root/'MultiPoolReservationLedgerV1.hpp').read_text()
scope=(root/'MultiPoolScopedAllocationV1.hpp').read_text()
anchor='e.generation == std::numeric_limits<std::uint64_t>::max()'
assert ledger.count(anchor)==1
ledger=ledger.replace(anchor,'e.generation == RETIREMENT_LIMIT')
def run(l,s,flags,limit=4):
    with tempfile.TemporaryDirectory() as tmp:
        d=Path(tmp); (d/'MultiPoolReservationLedgerV1.hpp').write_text(l); (d/'MultiPoolScopedAllocationV1.hpp').write_text(s)
        (d/'test.cpp').write_bytes(test.read_bytes()); exe=d/'test'
        subprocess.run([os.environ.get('CXX','g++'),'-std=c++20','-Wall','-Wextra','-Werror','-pthread',f'-DRETIREMENT_LIMIT={limit}',*flags,str(d/'test.cpp'),'-o',str(exe)],check=True,timeout=60)
        return subprocess.run([str(exe)],capture_output=True,text=True,timeout=60)
for mode,flags in [('O0',['-O0']),('O2',['-O2']),('san',['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-fno-pie','-no-pie'])]:
    for limit in (2,3,4,8):
        n=limit-1
        expected=f'REPEATED_NATIVE_PASS limit={limit} rounds={18*n} release_callbacks={36*n} denial_probes={192*n} success={12*n} first_fail={12*n} second_fail={12*n}'
        r=run(ledger,scope,flags,limit)
        assert r.returncode==0 and not r.stderr and r.stdout.strip()==expected,(mode,limit,r.returncode,r.stdout,r.stderr)
        print(mode,r.stdout.strip(),flush=True)
release='for (auto& p : ptrs_) if (p) backing_.release(std::exchange(p, nullptr));'
refund='if (!ledger_.acknowledge_reclaim(*receipt_)) std::terminate();'
old=release+'\n        // The ledger is debited until every allocation has been relinquished.\n        '+refund
for name,which,old,new in [('early-refund','scope',old,refund+'\n        '+release),('skip-second-release','scope',release,'if (ptrs_[0]) backing_.release(std::exchange(ptrs_[0], nullptr));'),('reuse-retired','ledger','e.active || e.generation == RETIREMENT_LIMIT','e.active'),('premature-retirement','ledger','e.generation == RETIREMENT_LIMIT','e.generation == RETIREMENT_LIMIT - 1'),('lost-generation','ledger','++e.generation;','(void)e.generation;')]:
    src=scope if which=='scope' else ledger
    assert src.count(old)==1,name
    r=run(ledger if which=='scope' else src.replace(old,new),scope if which=='ledger' else src.replace(old,new),['-O2'])
    assert r.returncode==-signal.SIGABRT,(name,r.returncode,r.stdout,r.stderr)
    print('REPEATED_NATIVE_MUTANT_DETECTED',name,flush=True)
print('REPEATED_NATIVE_MATRIX_PASS modes=3 limits=4 rounds=702 mutants=5',flush=True)
