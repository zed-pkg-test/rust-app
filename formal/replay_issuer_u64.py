from pathlib import Path
import subprocess, sys

s = Path(sys.argv[1]).read_text()

def check(solve):
    assert solve(s)==['unsat']*7+['sat']*3
    for name, old, new, i in [
        ('lost-advance', '(bvadd next one)', 'next', 1),
        ('wrap-to-one', '(bvadd next one)', '(ite (= next max) one (bvadd next one))', 6),
        ('mint-on-exhaustion', '(ite (and ok (distinct next z)) next z)', '(ite ok (ite (= next z) one next) z)', 4),
        ('consume-on-denial', '(ite (and ok (distinct next z)) next z)', '(ite (distinct next z) next z)', 5)]:
        assert s.count(old)==1,name
        r=solve(s.replace(old,new))
        assert len(r)==10 and r[i]=='sat',(name,r)
        print('JAVA_ISSUER_MUTANT_DETECTED',name)
    print('JAVA_ISSUER_U64_PASS unsat=7 sat=3 mutants=4')

def cli(t):
    r=subprocess.run(['z3','-in'],input=t,text=True,capture_output=True,check=True,timeout=60)
    assert not r.stderr,r.stderr
    return r.stdout.split()

if __name__=='__main__':
    check(cli)
