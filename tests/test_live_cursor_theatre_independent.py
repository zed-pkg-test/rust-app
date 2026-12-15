"""Independent SQLite stores: trusted decision oracle, not Raft or guest code."""
import hashlib
import json
import os
import signal
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path
from threading import Barrier

TX = "transfer-1"
AMOUNT = 7


def connect(path, *, create=False):
    if not create and not path.is_file():
        raise ValueError("missing provisioned store")
    db = sqlite3.connect(path.resolve().as_uri() + ("?mode=rwc" if create else "?mode=rw"),
                         uri=True, isolation_level=None, timeout=10)
    db.execute("PRAGMA synchronous=FULL")
    db.execute("PRAGMA foreign_keys=ON")
    return db


def provision(path, ddl):
    # Fixture provisioning only. Recovery uses existing files, never this function.
    if path.exists():
        raise ValueError("already provisioned")
    with closing(connect(path, create=True)) as db:
        if db.execute("PRAGMA journal_mode=WAL").fetchone() != ("wal",):
            raise RuntimeError("WAL unavailable")
        db.executescript(ddl)


def manifest(n):
    if n not in (3, 5):
        raise ValueError("unsupported fixture size")
    return tuple((i, 1, -AMOUNT if i == 0 else AMOUNT if i == 1 else 0)
                 for i in range(n))


def digest(plan):
    return hashlib.sha256(json.dumps(plan, separators=(",", ":")).encode()).hexdigest()


def tx_scope(n):
    return digest((TX, manifest(n)))


def atomic(path, fn, cut=lambda _: None):
    if not path.is_file():
        raise ValueError("missing provisioned store")
    with closing(connect(path)) as db:
        db.execute("BEGIN IMMEDIATE")
        try:
            result = fn(db)
            cut("before")
            db.execute("COMMIT")
            cut("after")
            return result
        finally:
            if db.in_transaction:
                db.execute("ROLLBACK")


def participant(root, i):
    if type(i) is not int or not 0 <= i < 5:
        raise ValueError("invalid fixture participant")
    return root / ("participant-%d.sqlite" % i)


def coordinator(root):
    return root / "coordinator.sqlite"


def setup(root, n):
    scope = tx_scope(n)
    provision(coordinator(root), """
      CREATE TABLE tx(id TEXT PRIMARY KEY, scope TEXT NOT NULL, n INTEGER NOT NULL,
        decision TEXT NOT NULL CHECK(decision IN ('pending','commit','abort'))) STRICT;
      CREATE TABLE prepared(i INTEGER PRIMARY KEY, scope TEXT NOT NULL) STRICT;
      CREATE TABLE applied(i INTEGER PRIMARY KEY, scope TEXT NOT NULL) STRICT;
      CREATE TABLE outbox(id TEXT PRIMARY KEY, scope TEXT NOT NULL) STRICT;
    """)
    atomic(coordinator(root), lambda db: db.execute(
        "INSERT INTO tx VALUES(?,?,?,'pending')", (TX, scope, n)))
    for i, epoch, delta in manifest(n):
        provision(participant(root, i), """
          CREATE TABLE actor(i INTEGER PRIMARY KEY, epoch INTEGER NOT NULL,
            balance INTEGER NOT NULL CHECK(balance>=0)) STRICT;
          CREATE TABLE intent(id TEXT PRIMARY KEY, scope TEXT NOT NULL,
            delta INTEGER NOT NULL, phase TEXT NOT NULL
            CHECK(phase IN ('prepared','commit','abort'))) STRICT;
          CREATE TABLE journal(id TEXT PRIMARY KEY, delta INTEGER NOT NULL) STRICT;
        """)
        atomic(participant(root, i), lambda db: db.execute(
            "INSERT INTO actor VALUES(?,?,?)", (i, epoch, 100 if i == 0 else 0)))


def read_tx(root, n):
    with closing(connect(coordinator(root))) as db:
        row = db.execute("SELECT scope,n,decision FROM tx WHERE id=?", (TX,)).fetchone()
    if row is None or row[:2] != (tx_scope(n), n):
        raise ValueError("wrong transaction scope")
    return row[2]


def prepare(root, n, i, epoch=1, cut=lambda _: None):
    _, expected, delta = manifest(n)[i]
    scope = tx_scope(n)
    # This read is a hint, not the commit/abort authority. A delayed prepare
    # after abort is prevented by the local abort tombstone once delivered.
    if read_tx(root, n) != "pending":
        return "decided"
    def action(db):
        actor = db.execute("SELECT i,epoch,balance FROM actor").fetchone()
        if actor[:2] != (i, epoch) or epoch != expected:
            return "fenced"
        prior = db.execute("SELECT scope,delta,phase FROM intent WHERE id=?", (TX,)).fetchone()
        if prior is not None:
            if prior[:2] != (scope, delta):
                return "collision"
            return prior[2]
        if actor[2] + delta < 0:
            return "insufficient"
        db.execute("INSERT INTO intent VALUES(?,?,?,'prepared')", (TX, scope, delta))
        return "prepared"
    return atomic(participant(root, i), action, cut)


def collect_prepare(root, n, i):
    scope = tx_scope(n)
    # Trusted direct durable store read; no caller-provided receipt is accepted.
    with closing(connect(participant(root, i))) as db:
        row = db.execute("SELECT scope,delta,phase FROM intent WHERE id=?", (TX,)).fetchone()
    if row != (scope, manifest(n)[i][2], "prepared"):
        return "missing"
    def action(db):
        if db.execute("SELECT decision FROM tx WHERE id=?", (TX,)).fetchone() != ("pending",):
            return "decided"
        db.execute("INSERT OR IGNORE INTO prepared VALUES(?,?)", (i, scope))
        return "recorded"
    return atomic(coordinator(root), action)


def decide(root, n, desired, cut=lambda _: None):
    if desired not in ("commit", "abort"):
        raise ValueError("invalid decision")
    scope = tx_scope(n)
    def action(db):
        row = db.execute("SELECT scope,n,decision FROM tx WHERE id=?", (TX,)).fetchone()
        if row[:2] != (scope, n):
            raise ValueError("scope mismatch")
        if row[2] != "pending":
            return row[2]
        if desired == "commit" and list(db.execute("SELECT i,scope FROM prepared ORDER BY i")) != [(i,scope) for i in range(n)]:
            return "in_doubt"
        db.execute("UPDATE tx SET decision=? WHERE id=?", (desired, TX))
        return desired
    return atomic(coordinator(root), action, cut)


def settle(root, n, i, cut=lambda _: None):
    decision = read_tx(root, n)
    scope, delta = tx_scope(n), manifest(n)[i][2]
    if decision == "pending":
        return "in_doubt"
    def action(db):
        row = db.execute("SELECT scope,delta,phase FROM intent WHERE id=?", (TX,)).fetchone()
        if row is not None and row[:2] != (scope, delta):
            raise ValueError("intent mismatch")
        if row is not None and row[2] in ("commit","abort"):
            if row[2] != decision:
                raise ValueError("contradictory decision")
            return decision
        if decision == "commit":
            if row is None:
                raise ValueError("missing durable prepare")
            db.execute("UPDATE actor SET balance=balance+? WHERE i=?", (delta,i))
            db.execute("INSERT INTO journal VALUES(?,?)", (TX,delta))
            db.execute("UPDATE intent SET phase='commit' WHERE id=?", (TX,))
        else:
            db.execute("INSERT INTO intent VALUES(?,?,?,'abort') ON CONFLICT(id) DO UPDATE SET phase='abort'", (TX,scope,delta))
        return decision
    return atomic(participant(root,i),action,cut)


def collect_applied(root,n,i):
    scope, delta = tx_scope(n), manifest(n)[i][2]
    with closing(connect(participant(root,i))) as db:
        row = db.execute("SELECT scope,delta,phase FROM intent WHERE id=?", (TX,)).fetchone()
        journal = db.execute("SELECT delta FROM journal WHERE id=?", (TX,)).fetchone()
    if row != (scope,delta,"commit") or journal != (delta,):
        return "missing"
    def action(db):
        if db.execute("SELECT decision FROM tx WHERE id=?", (TX,)).fetchone() != ("commit",):
            raise ValueError("no commit decision")
        db.execute("INSERT OR IGNORE INTO applied VALUES(?,?)",(i,scope))
        return "recorded"
    return atomic(coordinator(root),action)


def publish(root,n):
    scope=tx_scope(n)
    def action(db):
        if db.execute("SELECT decision FROM tx WHERE id=?", (TX,)).fetchone() != ("commit",):
            return "blocked"
        if list(db.execute("SELECT i,scope FROM applied ORDER BY i")) != [(i,scope) for i in range(n)]:
            return "blocked"
        db.execute("INSERT OR IGNORE INTO outbox VALUES(?,?)",(TX,scope))
        return "eligible"
    return atomic(coordinator(root),action)


def snapshot(root,n):
    # Diagnostic only: not an application read protocol or atomic multi-store cut.
    balances=[]; journals=[]; phases=[]
    for i in range(n):
        with closing(connect(participant(root,i))) as db:
            balances.append(db.execute("SELECT balance FROM actor").fetchone()[0])
            journals.append(tuple(db.execute("SELECT id,delta FROM journal")))
            phases.append(tuple(db.execute("SELECT phase FROM intent")))
            if db.execute("PRAGMA integrity_check").fetchone()!=("ok",):
                raise ValueError("participant integrity failure")
    with closing(connect(coordinator(root))) as db:
        outbox=tuple(db.execute("SELECT id FROM outbox"))
        if db.execute("PRAGMA integrity_check").fetchone()!=("ok",):
            raise ValueError("coordinator integrity failure")
    return tuple(balances),tuple(journals),tuple(phases),outbox


class IndependentParticipants(unittest.TestCase):
    def fresh(self,n):
        d=tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        root=Path(d.name)
        setup(root,n)
        return root

    def ready(self,root,n):
        for i in range(n):
            self.assertEqual(prepare(root,n,i),"prepared")
            self.assertEqual(collect_prepare(root,n,i),"recorded")

    def finish(self,root,n):
        for i in range(n):
            self.assertEqual(settle(root,n,i),"commit")
            self.assertEqual(settle(root,n,i),"commit")
            self.assertEqual(collect_applied(root,n,i),"recorded")
        self.assertEqual(publish(root,n),"eligible")
        self.assertEqual(publish(root,n),"eligible")
        b,j,p,o=snapshot(root,n)
        self.assertEqual(b,(93,7)+(0,)*(n-2))
        self.assertEqual(j,tuple(((TX,x[2]),) for x in manifest(n)))
        self.assertEqual(p,((("commit",),),)*n)
        self.assertEqual(o,((TX,),))

    def test_prepare_and_completion_barriers(self):
        for n in (3,5):
            root=self.fresh(n)
            self.assertEqual(prepare(root,n,0,epoch=2),"fenced")
            for i in range(n-1):
                self.assertEqual(prepare(root,n,i),"prepared")
                self.assertEqual(collect_prepare(root,n,i),"recorded")
            self.assertEqual(collect_prepare(root,n,n-1),"missing")
            self.assertEqual(decide(root,n,"commit"),"in_doubt")
            self.assertEqual(settle(root,n,0),"in_doubt")
            self.assertEqual(publish(root,n),"blocked")
            self.assertEqual(prepare(root,n,n-1),"prepared")
            self.assertEqual(decide(root,n,"commit"),"in_doubt")
            self.assertEqual(collect_prepare(root,n,n-1),"recorded")
            self.assertEqual(decide(root,n,"commit"),"commit")
            self.assertEqual(decide(root,n,"abort"),"commit")
            self.assertEqual(settle(root,n,0),"commit")
            self.assertEqual(collect_applied(root,n,0),"recorded")
            self.assertEqual(publish(root,n),"blocked")
            self.finish(root,n)

    def test_abort_and_competing_decisions(self):
        for n in (3,5):
            for _ in range(8):
                root=self.fresh(n)
                self.ready(root,n)
                gate=Barrier(2,timeout=10)
                def contender(value):
                    gate.wait()
                    return decide(root,n,value)
                with ThreadPoolExecutor(max_workers=2) as pool:
                    a=pool.submit(contender,"commit"); b=pool.submit(contender,"abort")
                    first,second=a.result(timeout=20),b.result(timeout=20)
                self.assertEqual(first,second)
                if first=="commit":
                    self.finish(root,n)
                else:
                    for i in range(n):
                        self.assertEqual(settle(root,n,i),"abort")
                        self.assertEqual(prepare(root,n,i),"decided")
                    self.assertEqual(publish(root,n),"blocked")
                    self.assertEqual(snapshot(root,n)[0],(100,)+(0,)*(n-1))
                    self.assertEqual(snapshot(root,n)[1],((),)*n)
            root=self.fresh(n)
            self.assertEqual(prepare(root,n,0),"prepared")
            self.assertEqual(decide(root,n,"abort"),"abort")
            for i in range(n):
                self.assertEqual(settle(root,n,i),"abort")
            self.assertEqual(snapshot(root,n)[2],((("abort",),),)*n)
        print("16 competing durable decisions; 2 partial-prepare aborts")

    def test_missing_store_fails_closed(self):
        root=self.fresh(3)
        p=participant(root,0)
        p.unlink()
        with self.assertRaisesRegex(ValueError,"missing provisioned store"):
            collect_prepare(root,3,0)
        self.assertFalse(p.exists())
        c=coordinator(root)
        c.unlink()
        with self.assertRaisesRegex(ValueError,"missing provisioned store"):
            read_tx(root,3)
        self.assertFalse(c.exists())

    @unittest.skipUnless(os.name=="posix","requires POSIX SIGKILL")
    def test_real_crash_boundaries(self):
        for n in (3,5):
            for op in ("prepare","decide","settle"):
                for phase in ("before","after"):
                    root=self.fresh(n)
                    if op!="prepare":
                        self.ready(root,n)
                    if op=="settle":
                        self.assertEqual(decide(root,n,"commit"),"commit")
                    child=subprocess.run([sys.executable,__file__,"crash",str(root),str(n),op,phase],timeout=20)
                    self.assertEqual(child.returncode,-signal.SIGKILL)
                    if op=="prepare":
                        self.assertEqual(collect_prepare(root,n,0),"missing" if phase=="before" else "recorded")
                        self.ready(root,n)
                    if op=="decide":
                        self.assertEqual(read_tx(root,n),"pending" if phase=="before" else "commit")
                    if op=="settle":
                        self.assertEqual(collect_applied(root,n,0),"missing" if phase=="before" else "recorded")
                    self.assertEqual(decide(root,n,"commit"),"commit")
                    self.finish(root,n)
        print("12 real SIGKILL cuts across independent stores")


if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="crash":
        _,_,root,n,op,phase=sys.argv
        root,n=Path(root),int(n)
        def cut(where):
            if where==phase:
                os.kill(os.getpid(),signal.SIGKILL)
        if op=="prepare": prepare(root,n,0,cut=cut)
        elif op=="decide": decide(root,n,"commit",cut=cut)
        elif op=="settle": settle(root,n,0,cut=cut)
        else: raise ValueError("invalid crash operation")
        raise RuntimeError("crash boundary not reached")
    unittest.main()
