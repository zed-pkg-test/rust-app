"""Independent SQLite resource reservations, with a trusted local coordinator.

No production locking service, authenticated transport, or consensus claim.
Resource and coordinator stores are separate files; every read/write uses this
gate. One reader and one writer per fixture, immutable scoped operation IDs.
"""
import os
import signal
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path
from threading import Barrier
from test_live_cursor_theatre_independent import atomic, connect, provision

COORD = """
CREATE TABLE operation(id TEXT PRIMARY KEY, phase TEXT NOT NULL
 CHECK(phase IN ('acquire','active','commit','done','abort'))) STRICT;
INSERT INTO operation VALUES('r','acquire'),('w','acquire');
CREATE TABLE sample(i INTEGER PRIMARY KEY, value INTEGER NOT NULL) STRICT;
"""
RESOURCE = """
CREATE TABLE actor(slot INTEGER PRIMARY KEY CHECK(slot=1),value INTEGER NOT NULL) STRICT;
CREATE TABLE reservation(id TEXT PRIMARY KEY,phase TEXT NOT NULL CHECK(phase IN ('held','released'))) STRICT;
CREATE UNIQUE INDEX exclusive ON reservation(phase) WHERE phase='held';
CREATE TABLE applied(id TEXT PRIMARY KEY CHECK(id='w')) STRICT;
"""

def setup(root,n):
    if n not in (2,3): raise ValueError("fixture size")
    provision(root/"coordinator",COORD)
    for i in range(n):
        path=root/str(i)
        provision(path,RESOURCE)
        atomic(path,lambda db:db.execute("INSERT INTO actor VALUES(1,?)",(100 if i==0 else 0,)))

def inspect(root,i):
    with closing(connect(root/str(i))) as db:
        return (db.execute("SELECT value FROM actor").fetchone()[0],
                dict(db.execute("SELECT id,phase FROM reservation")),
                db.execute("SELECT count(*) FROM applied").fetchone()[0])

def phase(root,op):
    with closing(connect(root/"coordinator")) as db:
        return db.execute("SELECT phase FROM operation WHERE id=?",(op,)).fetchone()[0]

def local_claim(root,op,i,cut=lambda _:None):
    # Represents a delayed already-authorized request. A released tombstone
    # prevents re-acquisition even when a stale request reaches this store.
    def f(db):
        old=db.execute("SELECT phase FROM reservation WHERE id=?",(op,)).fetchone()
        if old: return old[0]
        if db.execute("SELECT 1 FROM reservation WHERE phase='held'").fetchone(): return "busy"
        if db.execute("INSERT INTO reservation VALUES(?,'held')",(op,)).rowcount!=1 or db.execute("SELECT phase FROM reservation WHERE id=?",(op,)).fetchone()!=("held",):raise ValueError("claim not durable")
        return "held"
    return atomic(root/str(i),f,cut)

def claim(root,op,i,cut=lambda _:None):
    if phase(root,op)!="acquire": return "decided"
    if any(inspect(root,j)[1].get(op)!="held" for j in range(i)):return "out_of_order"
    return local_claim(root,op,i,cut)

def transition(root,op,old,new):
    def f(db):
        row=db.execute("SELECT phase FROM operation WHERE id=?",(op,)).fetchone()
        if row==(new,):return new
        if row!=(old,):return "blocked"
        if db.execute("UPDATE operation SET phase=? WHERE id=?",(new,op)).rowcount!=1 or db.execute("SELECT phase FROM operation WHERE id=?",(op,)).fetchone()!=(new,):raise ValueError("transition not durable")
        return new
    return atomic(root/"coordinator",f)

def activate(root,op,n):
    if any(inspect(root,i)[1].get(op)!="held" for i in range(n)):return "blocked"
    return transition(root,op,"acquire","active" if op=="r" else "commit")

def read_sample(root,i):
    if phase(root,"r")!="active":return "blocked"
    # Reader holds an exclusive logical reservation until durable completion.
    def f(db):
        if db.execute("SELECT phase FROM reservation WHERE id='r'").fetchone()!=("held",):return None
        return db.execute("SELECT value FROM actor").fetchone()[0]
    v=atomic(root/str(i),f)
    if v is None:return "blocked"
    def persist(db):
        if db.execute("SELECT phase FROM operation WHERE id='r'").fetchone()!=("active",):return "blocked"
        old=db.execute("SELECT value FROM sample WHERE i=?",(i,)).fetchone()
        if old and old!=(v,):raise ValueError("sample changed")
        db.execute("INSERT OR IGNORE INTO sample VALUES(?,?)",(i,v))
        if db.execute("SELECT value FROM sample WHERE i=?",(i,)).fetchone()!=(v,):raise ValueError("sample not durable")
        return "sampled"
    return atomic(root/"coordinator",persist)

def finish_read(root,n):
    def f(db):
        if db.execute("SELECT phase FROM operation WHERE id='r'").fetchone()!=("active",):return None
        rows=list(db.execute("SELECT i,value FROM sample ORDER BY i"))
        if [i for i,_ in rows]!=list(range(n)):return None
        if db.execute("UPDATE operation SET phase='done' WHERE id='r'").rowcount!=1 or db.execute("SELECT phase FROM operation WHERE id='r'").fetchone()!=("done",):raise ValueError("read completion not durable")
        return tuple(v for _,v in rows)
    return atomic(root/"coordinator",f)

def apply(root,i,cut=lambda _:None):
    if phase(root,"w")!="commit":return "blocked"
    def f(db):
        if db.execute("SELECT 1 FROM applied WHERE id='w'").fetchone():return "applied"
        if db.execute("SELECT phase FROM reservation WHERE id='w'").fetchone()!=("held",):return "blocked"
        before=db.execute("SELECT value FROM actor WHERE slot=1").fetchone()[0]
        delta=-7 if i==0 else 7 if i==1 else 0
        if db.execute("UPDATE actor SET value=value+? WHERE slot=1",(delta,)).rowcount!=1:raise ValueError("effect suppressed")
        if db.execute("INSERT INTO applied VALUES('w')").rowcount!=1:raise ValueError("marker suppressed")
        if db.execute("SELECT value FROM actor WHERE slot=1").fetchone()!=(before+delta,) or db.execute("SELECT id FROM applied WHERE id='w'").fetchone()!=("w",):raise ValueError("effect readback mismatch")
        return "applied"
    return atomic(root/str(i),f,cut)

def finish_write(root,n):
    if any(inspect(root,i)[2]!=1 for i in range(n)):return "blocked"
    return transition(root,"w","commit","done")

def release(root,op,i,cut=lambda _:None):
    if phase(root,op) not in ("done","abort"):return "blocked"
    # Tombstone even a resource that was never acquired.
    def f(db):
        if db.execute("INSERT INTO reservation VALUES(?,'released') ON CONFLICT(id) DO UPDATE SET phase='released'",(op,)).rowcount!=1 or db.execute("SELECT phase FROM reservation WHERE id=?",(op,)).fetchone()!=("released",):raise ValueError("release not durable")
        return "released"
    return atomic(root/str(i),f,cut)

class PartialReservations(unittest.TestCase):
    def cut(self,root,verb,op,i,where):
        p=subprocess.run([sys.executable,__file__,"child",str(root),verb,op,str(i),where],capture_output=True,timeout=15)
        self.assertEqual(p.returncode,-signal.SIGKILL,p.stderr.decode())
    def test_suppressed_and_rewritten_transitions(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);setup(root,2)
            def fault(path,ddl,action,check):
                atomic(path,lambda db:db.execute(ddl))
                try:
                    with self.assertRaises(ValueError): action()
                    check()
                finally:atomic(path,lambda db:db.execute("DROP TRIGGER fault"))
            fault(root/"0","CREATE TRIGGER fault BEFORE INSERT ON reservation BEGIN SELECT RAISE(IGNORE); END",lambda:claim(root,"w",0),lambda:self.assertEqual(inspect(root,0)[1],{}))
            self.assertEqual(claim(root,"w",0),"held");self.assertEqual(claim(root,"w",1),"held")
            fault(root/"coordinator","CREATE TRIGGER fault BEFORE UPDATE ON operation BEGIN SELECT RAISE(IGNORE); END",lambda:activate(root,"w",2),lambda:self.assertEqual(phase(root,"w"),"acquire"))
            self.assertEqual(activate(root,"w",2),"commit")
            fault(root/"0","CREATE TRIGGER fault BEFORE INSERT ON applied BEGIN SELECT RAISE(IGNORE); END",lambda:apply(root,0),lambda:self.assertEqual(inspect(root,0)[::2],(100,0)))
            fault(root/"0","CREATE TRIGGER fault AFTER UPDATE ON actor BEGIN UPDATE actor SET value=99 WHERE slot=1; END",lambda:apply(root,0),lambda:self.assertEqual(inspect(root,0)[::2],(100,0)))
            self.assertEqual(apply(root,0),"applied");self.assertEqual(apply(root,1),"applied");self.assertEqual(finish_write(root,2),"done")
            fault(root/"0","CREATE TRIGGER fault BEFORE UPDATE ON reservation BEGIN SELECT RAISE(IGNORE); END",lambda:release(root,"w",0),lambda:self.assertEqual(inspect(root,0)[1]["w"],"held"))
            self.assertEqual(release(root,"w",0),"released")
        print("PARTIAL_RESERVATION_READBACK_PASS faults=5 guest_atto=0")

    def test_crash_acquire_apply_release(self):
        for n in (2,3):
            for where in ("before","after"):
                with tempfile.TemporaryDirectory() as tmp:
                    root=Path(tmp);setup(root,n)
                    self.assertEqual(claim(root,"w",1),"out_of_order")
                    self.cut(root,"claim","r",0,where)
                    self.assertEqual(inspect(root,0)[1].get("r"),"held" if where=="after" else None)
                    self.assertEqual(claim(root,"r",0),"held")
                    self.assertEqual(claim(root,"w",0),"busy")
                    self.assertEqual(activate(root,"r",n),"blocked")
                    self.assertEqual(read_sample(root,0),"blocked")
                    self.assertEqual(release(root,"r",0),"blocked")
                    for i in range(1,n):self.assertEqual(claim(root,"r",i),"held")
                    self.assertEqual(activate(root,"r",n),"active")
                    for i in range(n):self.assertEqual(read_sample(root,i),"sampled")
                    self.assertEqual(finish_read(root,n),(100,)+(0,)*(n-1))
                    self.cut(root,"release","r",0,where)
                    self.assertEqual(inspect(root,0)[1]["r"],"released" if where=="after" else "held")
                    self.assertEqual(release(root,"r",0),"released")
                    self.assertEqual(local_claim(root,"r",0),"released")
                    self.assertEqual(claim(root,"w",0),"held")
                    self.assertEqual(claim(root,"w",1),"busy")
                    for i in range(1,n):
                        self.assertEqual(release(root,"r",i),"released")
                        self.assertEqual(claim(root,"w",i),"held")
                    self.assertEqual(activate(root,"w",n),"commit")
                    self.cut(root,"apply","w",0,where)
                    self.assertEqual(inspect(root,0)[2],int(where=="after"))
                    self.assertEqual(apply(root,0),"applied")
                    self.assertEqual(finish_write(root,n),"blocked")
                    self.assertEqual(release(root,"w",0),"blocked")
                    for i in range(1,n):self.assertEqual(apply(root,i),"applied")
                    self.assertEqual(finish_write(root,n),"done")
                    for i in range(n):self.assertEqual(release(root,"w",i),"released")
                    self.assertEqual(tuple(inspect(root,i)[0] for i in range(n)),(93,7)+(0,)*(n-2))
                    self.assertTrue(all(inspect(root,i)[2]==1 for i in range(n)))
        print("PARTIAL_RESERVATION_CRASH_PASS cuts=12 configurations=2 guest_atto=0")
    def test_competing_first_acquisition_and_abort_tombstones(self):
        for _ in range(16):
            with tempfile.TemporaryDirectory() as tmp:
                root=Path(tmp);setup(root,3);gate=Barrier(2)
                def contend(op):
                    gate.wait(timeout=5)
                    return claim(root,op,0)
                with ThreadPoolExecutor(max_workers=2) as pool:
                    a=pool.submit(contend,"r");b=pool.submit(contend,"w")
                    results=[a.result(timeout=10),b.result(timeout=10)]
                self.assertEqual(sorted(results),["busy","held"])
                winner="r" if results[0]=="held" else "w";loser="w" if winner=="r" else "r"
                self.assertEqual(transition(root,winner,"acquire","abort"),"abort")
                for i in range(3):
                    self.assertEqual(release(root,winner,i),"released")
                    self.assertEqual(local_claim(root,winner,i),"released")
                    self.assertEqual(claim(root,loser,i),"held")
                self.assertEqual(activate(root,loser,3),"active" if loser=="r" else "commit")
        print("PARTIAL_RESERVATION_CONTENTION_PASS trials=16 guest_atto=0")

if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="child":
        _,_,p,verb,op,i,where=sys.argv
        def cut(point):
            if point==where:os.kill(os.getpid(),signal.SIGKILL)
        if verb=="claim":claim(Path(p),op,int(i),cut)
        elif verb=="release":release(Path(p),op,int(i),cut)
        elif verb=="apply":apply(Path(p),int(i),cut)
        sys.exit(99)
    unittest.main()
