from pathlib import Path
import os, re, resource, signal, subprocess, sys, tempfile
resource.setrlimit(resource.RLIMIT_CORE, (0,0))
header=Path(sys.argv[1]).read_text()
test=Path(sys.argv[2]).resolve()
def run(src,flags):
    with tempfile.TemporaryDirectory() as tmp:
        d=Path(tmp); (d/'MultiPoolReservationLedgerV1.hpp').write_text(src)
        exe=d/'test'
        subprocess.run([os.environ.get('CXX','g++'),'-std=c++20','-Wall','-Wextra','-Werror','-pthread',*flags,'-I',str(d),str(test),'-o',str(exe)],check=True,timeout=60)
        return subprocess.run([str(exe)],capture_output=True,text=True,timeout=60)
for mode,flags in [('O0',['-O0']),('O2',['-O2']),('san',['-O1','-g','-fsanitize=address,undefined','-fno-sanitize-recover=all','-fno-pie','-no-pie']), ('tsan',['-O1','-g','-fsanitize=thread','-fno-pie','-no-pie'])]:
    r=run(header,flags)
    assert r.returncode==0 and not r.stderr,(mode,r.returncode,r.stderr)
    m=re.fullmatch(r'THREE_POOL_HISTORY_PASS rounds=512 calls=(\d+) admissions=(\d+) refunds=(\d+) denials=(\d+) oracle_controls=2\n',r.stdout)
    assert m,r.stdout
    calls,a,f,d=map(int,m.groups());assert calls==a+f+d and a==f and d==2048 and a>0
    print(mode,r.stdout.strip(),flush=True)
for name,old,new in [
    ('third-capacity','if (*request[i] > cap_[i] - used_[i]) return std::nullopt;','if (i != 2 && *request[i] > cap_[i] - used_[i]) return std::nullopt;'),
    ('slot-overwrite','if (e.active || e.generation ==','if (e.generation =='),
    ('duplicate-refund','if (!e.active || e.generation != r.generation_) return false;','if (false) return false;')]:
    assert header.count(old)==1,name
    r=run(header.replace(old,new),['-O2'])
    assert r.returncode==-signal.SIGABRT,(name,r.returncode,r.stdout,r.stderr)
    print('THREE_POOL_MUTANT_DETECTED',name,flush=True)
print('THREE_POOL_MATRIX_PASS modes=4 rounds=2048 mutants=3',flush=True)
