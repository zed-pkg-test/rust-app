// HOST_WITNESS: SQLite local process-exit and competing-writer checks only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawn, spawnSync } from 'node:child_process';

async function writer() {
  const [file, json, cut, gate] = process.argv.slice(1);
  const req = JSON.parse(json);
  const db = new DatabaseSync(file);
  db.exec('PRAGMA busy_timeout=5000; PRAGMA synchronous=FULL;');
  const quit = point => { if (cut === point) process.exit(42); };
  if (gate === 'gate') {
    process.stdout.write('READY\n');
    await new Promise(resolve => process.stdin.once('data', resolve));
  }
  quit('before_begin');
  db.exec('BEGIN IMMEDIATE');
  let result;
  try {
    const active = db.prepare('SELECT epoch, artifact, value, highwater FROM active WHERE slot=1').get();
    const old = db.prepare('SELECT expected, artifact, epoch FROM receipt WHERE id=?').get(req.id);
    if (old) {
      result = old.expected === req.expected && old.artifact === req.artifact
        ? {status:'existing', epoch:old.epoch} : {status:'conflict'};
    } else if (!Number.isSafeInteger(req.id) || req.id <= active.highwater ||
               !Number.isSafeInteger(req.expected) || !['v1','v2'].includes(req.artifact)) {
      result = {status:'invalid_or_expired'};
    } else if (active.epoch !== req.expected || active.artifact === req.artifact) {
      result = {status:'stale_or_invalid'};
    } else if (db.prepare('SELECT count(*) AS n FROM receipt').get().n >= 2) {
      result = {status:'capacity'};
    } else {
      const epoch = active.epoch + 1;
      const changed = db.prepare('UPDATE active SET epoch=?, artifact=?, highwater=? WHERE slot=1 AND epoch=?')
        .run(epoch, req.artifact, req.id, req.expected).changes;
      if (changed !== 1) throw Error('CAS did not update exactly one row');
      quit('after_state');
      db.prepare('INSERT INTO receipt(id,expected,artifact,epoch) VALUES(?,?,?,?)')
        .run(req.id,req.expected,req.artifact,epoch);
      quit('after_receipt');
      result = {status:'committed', epoch};
    }
    db.exec('COMMIT');
  } catch (e) { db.exec('ROLLBACK'); throw e; }
  quit('after_commit');
  db.close();
  console.log(JSON.stringify(result));
}
const child = "import {DatabaseSync} from 'node:sqlite';\n" + writer.toString() + '\nawait writer();\n';
const env = {PATH:process.env.PATH || ''};
const initial = {epoch:1,artifact:'v1',value:17,highwater:0};
const request = {id:1,expected:1,artifact:'v2'};
const rollback = {id:2,expected:2,artifact:'v1'};
function fixture() {
  const dir = mkdtempSync(join(tmpdir(),'atto-deployment-sqlite-'));
  const file = join(dir,'state.db');
  const db = new DatabaseSync(file);
  db.exec(`PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
    CREATE TABLE active(slot INTEGER PRIMARY KEY CHECK(slot=1), epoch INTEGER NOT NULL CHECK(epoch>=1),
      artifact TEXT NOT NULL CHECK(artifact IN ('v1','v2')), value INTEGER NOT NULL, highwater INTEGER NOT NULL);
    CREATE TABLE receipt(id INTEGER PRIMARY KEY, expected INTEGER NOT NULL, artifact TEXT NOT NULL,
      epoch INTEGER NOT NULL UNIQUE CHECK(epoch=expected+1));
    INSERT INTO active VALUES(1,1,'v1',17,0);`);
  db.close();
  return {file, close:()=>rmSync(dir,{recursive:true,force:true})};
}
function read(file) {
  const db = new DatabaseSync(file);
  try {
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check,'ok');
    return {active:{...db.prepare('SELECT epoch,artifact,value,highwater FROM active').get()},
      receipts:db.prepare('SELECT id,expected,artifact,epoch FROM receipt ORDER BY epoch').all().map(x=>({...x}))};
  } finally { db.close(); }
}
function args(file,req,cut='none',gate='none') {
  return ['--no-warnings','--input-type=module','-e',child,file,JSON.stringify(req),cut,gate];
}
function invoke(file,req,cut='none') {
  const p=spawnSync(process.execPath,args(file,req,cut),{encoding:'utf8',timeout:10000,maxBuffer:65536,env});
  assert.ifError(p.error); assert.equal(p.signal,null); assert.equal(p.stderr,'');
  if(cut!=='none') { assert.equal(p.status,42); assert.equal(p.stdout,''); return null; }
  assert.equal(p.status,0); return JSON.parse(p.stdout);
}
function contender(file,req) {
  const p=spawn(process.execPath,args(file,req,'none','gate'),{env,stdio:['pipe','pipe','pipe']});
  let out='',err='',mark,fail;
  const ready=new Promise((resolve,reject)=>{mark=resolve;fail=reject;});
  const done=new Promise((resolve,reject)=>{
    p.stdout.setEncoding('utf8');p.stderr.setEncoding('utf8');
    p.stdout.on('data',s=>{out+=s;if(out.startsWith('READY\n'))mark();});
    p.stderr.on('data',s=>{err+=s;});
    p.on('error',e=>{fail(e);reject(e);});
    p.on('close',(code,signal)=>{
      clearTimeout(timer);
      try {assert.equal(code,0);assert.equal(signal,null);assert.equal(err,'');
        assert.ok(out.startsWith('READY\n'));resolve(JSON.parse(out.slice(6)));}
      catch(e){fail(e);reject(e);}
    });
    const timer=setTimeout(()=>{p.kill();},12000);
  });
  return {ready,done,start:()=>p.stdin.end('go\n'),stop:()=>p.kill()};
}
async function compete(file,a,b) {
  const x=contender(file,a),y=contender(file,b);
  const both=Promise.all([x.done,y.done]);both.catch(()=>{});
  try {await Promise.all([x.ready,y.ready]);x.start();y.start();return await both;}
  finally {x.stop();y.stop();await Promise.allSettled([x.done,y.done]);}
}
for(const cut of ['before_begin','after_state','after_receipt','after_commit']) {
  test('SQLite process-exit reconciliation: '+cut,()=>{
    const f=fixture();
    try {
      assert.equal(invoke(f.file,request,cut),null);
      const committed=cut==='after_commit';
      assert.deepEqual(read(f.file),{active:committed?{epoch:2,artifact:'v2',value:17,highwater:1}:initial,
        receipts:committed?[{...request,epoch:2}]:[]});
      assert.deepEqual(invoke(f.file,request),{status:committed?'existing':'committed',epoch:2});
      assert.deepEqual(invoke(f.file,{...request,artifact:'v1'}),{status:'conflict'});
      assert.deepEqual(invoke(f.file,{id:2,expected:1,artifact:'v1'}),{status:'stale_or_invalid'});
      assert.deepEqual(invoke(f.file,rollback),{status:'committed',epoch:3});
      assert.deepEqual(invoke(f.file,request),{status:'existing',epoch:2});
      assert.deepEqual(invoke(f.file,{id:3,expected:3,artifact:'v2'}),{status:'capacity'});
      assert.deepEqual(read(f.file),{active:{epoch:3,artifact:'v1',value:17,highwater:2},
        receipts:[{...request,epoch:2},{...rollback,epoch:3}]});
    } finally {f.close();}
  });
}
test('two independent writers compete for the same expected epoch',async()=>{
  const f=fixture();try {
    const got=await compete(f.file,request,{...request,id:2});
    const s=read(f.file);assert.equal(s.active.epoch,2);assert.equal(s.active.value,17);
    assert.equal(s.receipts.length,1);assert.equal(s.receipts[0].id,s.active.highwater);
    const winner=s.receipts[0].id;assert.ok(winner===1||winner===2);
    assert.deepEqual(got[winner-1],{status:'committed',epoch:2});
    assert.deepEqual(got[2-winner],{status:winner===1?'stale_or_invalid':'invalid_or_expired'});
  } finally {f.close();}
});
test('two independent writers retry the same immutable request',async()=>{
  const f=fixture();try {
    const got=await compete(f.file,request,request);
    assert.deepEqual(got.map(x=>x.status).sort(),['committed','existing']);
    assert.deepEqual(got.map(x=>x.epoch),[2,2]);
    assert.deepEqual(read(f.file),{active:{epoch:2,artifact:'v2',value:17,highwater:1},receipts:[{...request,epoch:2}]});
  } finally {f.close();}
});
