"""Trusted host reference: atomic SQLite effect+receipt; no external side effects."""
import itertools
import os
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def connect(path):
    db = sqlite3.connect(path, timeout=10, isolation_level=None)
    db.execute('PRAGMA journal_mode=WAL')
    db.execute('PRAGMA synchronous=FULL')
    return db


def receiver(path, crash):
    with connect(path) as db:
        db.execute('BEGIN IMMEDIATE')
        db.execute('INSERT OR IGNORE INTO effects VALUES (1, 42)')
        db.execute('INSERT OR IGNORE INTO receipts VALUES (1, 42)')
        if crash == 'before':
            os._exit(71)
        db.execute('COMMIT')
        if crash == 'after':
            os._exit(72)
        require(db.execute('SELECT value FROM receipts WHERE id=1').fetchone() == (42,), 'receipt')


def sender(path, crash):
    with connect(path) as db:
        db.execute('BEGIN IMMEDIATE')
        db.execute('UPDATE attempts SET phase=2 WHERE id=1 AND phase=1')
        if crash == 'before':
            os._exit(71)
        db.execute('COMMIT')
        if crash == 'after':
            os._exit(72)


def run(role, path, crash):
    child = subprocess.run([sys.executable, __file__, role, str(path), crash], timeout=15)
    require(child.returncode == {'before': 71, 'after': 72, 'none': 0}[crash], 'child exit')


def main():
    cases = 0
    for rc, sc, retries in itertools.product(('before', 'after', 'none'), ('before', 'after', 'none'), (1, 2, 3)):
        with tempfile.TemporaryDirectory() as root:
            r, s = Path(root)/'receiver.db', Path(root)/'sender.db'
            with connect(r) as db:
                db.executescript('CREATE TABLE effects(id INTEGER PRIMARY KEY, value INTEGER NOT NULL); CREATE TABLE receipts(id INTEGER PRIMARY KEY, value INTEGER NOT NULL);')
            with connect(s) as db:
                db.executescript('CREATE TABLE attempts(id INTEGER PRIMARY KEY, phase INTEGER NOT NULL CHECK(phase BETWEEN 1 AND 3)); INSERT INTO attempts VALUES(1,1);')
            run('receiver', r, rc)
            with connect(r) as db:
                expected = 0 if rc == 'before' else 1
                require(db.execute('SELECT count(*) FROM effects').fetchone() == (expected,), 'effect atomicity')
                require(db.execute('SELECT count(*) FROM receipts').fetchone() == (expected,), 'receipt atomicity')
            for _ in range(retries):
                run('receiver', r, 'none')
            with connect(r) as db:
                require(db.execute('SELECT * FROM effects').fetchall() == [(1,42)], 'effect repeated')
                require(db.execute('SELECT * FROM receipts').fetchall() == [(1,42)], 'receipt missing')
            run('sender', s, sc)
            with connect(s) as db:
                phase = 1 if sc == 'before' else 2
                require(db.execute('SELECT phase FROM attempts').fetchone() == (phase,), 'sender atomicity')
                require(db.execute('SELECT count(*) FROM attempts WHERE phase<3').fetchone() == (1,), 'early credit release')
            run('sender', s, 'none')
            with connect(s) as db:
                for _ in range(retries):
                    db.execute('UPDATE attempts SET phase=3 WHERE id=1 AND phase=2')
                require(db.execute('SELECT phase FROM attempts').fetchone() == (3,), 'not retired')
                require(db.execute('SELECT count(*) FROM attempts WHERE phase<3').fetchone() == (0,), 'credit retained')
                require(db.execute('PRAGMA integrity_check').fetchone() == ('ok',), 'sender integrity')
            with connect(r) as db:
                require(db.execute('PRAGMA integrity_check').fetchone() == ('ok',), 'receiver integrity')
            cases += 1
    print(f'SETTLEMENT_SQLITE_PASS cases={cases}')


if __name__ == '__main__':
    if len(sys.argv) == 4:
        {'receiver': receiver, 'sender': sender}[sys.argv[1]](sys.argv[2], sys.argv[3])
    else:
        main()
