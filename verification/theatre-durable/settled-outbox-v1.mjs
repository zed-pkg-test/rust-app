// HOST ONLY: SQLite outbox and subscriber effect/dedup reference.
// Trusted fixture supplies the immutable committed decision and enrolled keys.
// No production Ensemble, Raft, Director authority or transport is certified.
import assert from 'node:assert/strict';
import {createHash,createPrivateKey,createPublicKey,sign,verify} from 'node:crypto';
import {DatabaseSync} from 'node:sqlite';
import {mkdtempSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
const hash=b=>createHash('sha256').update(b).digest(),eq=(a,b)=>a!==null&&a!==undefined&&Buffer.from(a).equals(b);
const plan=hash('fixture committed plan'),payload=Buffer.from('committed transfer'),event=hash(Buffer.concat([Buffer.from('atto-fixture-event-v1\0'),plan]));
const digest=hash(payload),ids=[1,2,3],epoch=Buffer.alloc(8);epoch.writeBigUInt64BE(9007199254740993n);
const key=i=>createPrivateKey({key:Buffer.concat([Buffer.from('302e020100300506032b657004220420','hex'),Buffer.alloc(32,i)]),type:'pkcs8',format:'der'});
const pubs=ids.map(i=>createPublicKey(key(i)));
const msg=i=>Buffer.concat([Buffer.from('atto-fixture-settled-v1\0'),plan,event,digest,Buffer.alloc(16,i),epoch]);
function open(path){
  const db=new DatabaseSync(path);
  db.exec('PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA busy_timeout=3000');
  assert.equal(db.prepare('PRAGMA journal_mode').get().journal_mode,'wal');
  assert.equal(db.prepare('PRAGMA synchronous').get().synchronous,2);
  return db;
}
function atomic(db,f){
  db.exec('BEGIN IMMEDIATE');
  try{const result=f();db.exec('COMMIT');return result}
  catch(e){if(db.isTransaction)db.exec('ROLLBACK');throw e}
}
function owner(db,i){
  const row=db.prepare("SELECT id,CASE WHEN typeof(epoch)='blob' AND length(epoch)=8 THEN epoch END AS epoch,CASE WHEN typeof(pk)='blob' AND length(pk)=44 THEN pk END AS pk FROM owner WHERE slot=1").get();
  assert(row&&row.id===i&&eq(row.epoch,epoch)&&eq(row.pk,pubs[i-1].export({type:'spki',format:'der'})));
}
function settle(db,i){
  assert(ids.includes(i));
  atomic(db,()=>{
    owner(db,i);
    const prior=db.prepare('SELECT event,digest FROM settled WHERE slot=1').get();
    if(!prior)assert.equal(db.prepare('INSERT INTO settled VALUES(1,?,?)').run(event,digest).changes,1);
    const stored=db.prepare('SELECT event,digest FROM settled WHERE slot=1').get();
    owner(db,i);assert(stored&&eq(stored.event,event)&&eq(stored.digest,digest));
  });
  return {i,sig:sign(null,msg(i),key(i))};
}
function evidence(receipts){
  assert.equal(receipts.length,ids.length);
  const seen=new Set();
  for(const r of receipts){
    assert(ids.includes(r.i)&&!seen.has(r.i)&&r.sig.length===64&&verify(null,msg(r.i),pubs[r.i-1],r.sig));
    seen.add(r.i);
  }
  return Buffer.concat(receipts.slice().sort((a,b)=>a.i-b.i).map(r=>r.sig));
}
function recover(db){
  const row=db.prepare("SELECT CASE WHEN typeof(digest)='blob' AND length(digest)=32 THEN digest END AS digest,CASE WHEN typeof(payload)='blob' AND length(payload)<=1024 THEN payload END AS payload,CASE WHEN typeof(evidence)='blob' AND length(evidence)=192 THEN evidence END AS evidence FROM outbox WHERE id=?").get(event);
  if(!row)return null;
  assert(eq(row.digest,digest)&&eq(row.payload,payload)&&row.evidence);
  const bytes=Buffer.from(row.evidence);
  assert.deepEqual(evidence(ids.map((i,j)=>({i,sig:bytes.subarray(j*64,(j+1)*64)}))),bytes);
  return {id:event,payload:Buffer.from(row.payload),evidence:bytes};
}
function publish(db,receipts){
  const proof=evidence(receipts);
  return atomic(db,()=>{
    const prior=recover(db);
    if(!prior)assert.equal(db.prepare('INSERT INTO outbox VALUES(?,?,?,?)').run(event,digest,payload,proof).changes,1);
    const stored=recover(db);assert(stored&&eq(stored.evidence,proof));
    return !prior;
  });
}
// Trusted publisher fixture key is distinct from participant keys.
const publicationMessage=proof=>Buffer.concat([Buffer.from('atto-fixture-publication-v1\0'),plan,event,digest,hash(proof)]);
function delivery(db){
  const row=recover(db);
  if(!row)return null;
  assert(!db.isTransaction); // Never export a signature for an uncommitted row.
  return {...row,signature:sign(null,publicationMessage(row.evidence),key(9))};
}
function consume(db,frame){
  const {id,payload:body,evidence:proof,signature}=frame;
  assert(eq(id,event)&&Buffer.isBuffer(body)&&body.length<=1024&&eq(hash(body),digest));
  assert(Buffer.isBuffer(proof)&&proof.length===192&&Buffer.isBuffer(signature)&&signature.length===64);
  evidence(ids.map((i,j)=>({i,sig:proof.subarray(j*64,(j+1)*64)})));
  assert(verify(null,publicationMessage(proof),createPublicKey(key(9)),signature));
  return atomic(db,()=>{
    const prior=db.prepare('SELECT digest FROM dedup WHERE id=?').get(id);
    if(prior){assert(eq(prior.digest,digest));return false}
    const old=db.prepare('SELECT count FROM effect WHERE slot=1').get().count;
    assert.equal(db.prepare('UPDATE effect SET count=count+1 WHERE slot=1').run().changes,1);
    assert.equal(db.prepare('INSERT INTO dedup VALUES(?,?)').run(id,digest).changes,1);
    assert.equal(db.prepare('SELECT count FROM effect WHERE slot=1').get().count,old+1);
    assert(eq(db.prepare('SELECT digest FROM dedup WHERE id=?').get(id)?.digest,digest));
    return true;
  });
}
function fault(db,ddl,fn,unchanged){
  db.exec(ddl);
  try{assert.throws(fn);unchanged()}finally{db.exec('DROP TRIGGER fault')}
}
if(process.argv[2]==='subscriber-crash'){
  const db=open(process.argv[3]),frame=Object.fromEntries(Object.entries(JSON.parse(process.argv[4])).map(([k,v])=>[k,Buffer.from(v,'hex')]));
  assert(consume(db,frame));process.kill(process.pid,'SIGKILL');
}else{
  const root=mkdtempSync(join(tmpdir(),'theatre-outbox-')),resources=ids.map(i=>open(join(root,'r'+i))),publisher=open(join(root,'out')),subpath=join(root,'sub'),subscriber=open(subpath);
  try{
    for(const [j,r] of resources.entries()){
      r.exec('CREATE TABLE owner(slot INTEGER PRIMARY KEY CHECK(slot=1),id INTEGER NOT NULL,epoch BLOB NOT NULL,pk BLOB NOT NULL) STRICT; CREATE TABLE settled(slot INTEGER PRIMARY KEY CHECK(slot=1),event BLOB NOT NULL,digest BLOB NOT NULL) STRICT');
      r.prepare('INSERT INTO owner VALUES(1,?,?,?)').run(j+1,epoch,pubs[j].export({type:'spki',format:'der'}));
    }
    assert.throws(()=>settle(resources[0],2));
    publisher.exec('CREATE TABLE outbox(id BLOB PRIMARY KEY,digest BLOB NOT NULL,payload BLOB NOT NULL,evidence BLOB NOT NULL) STRICT');
    subscriber.exec('CREATE TABLE dedup(id BLOB PRIMARY KEY,digest BLOB NOT NULL) STRICT; CREATE TABLE effect(slot INTEGER PRIMARY KEY CHECK(slot=1),count INTEGER NOT NULL) STRICT; INSERT INTO effect VALUES(1,0)');
    const emptyR=()=>assert.equal(resources[0].prepare('SELECT count(*) c FROM settled').get().c,0);
    fault(resources[0],"CREATE TRIGGER fault BEFORE INSERT ON settled BEGIN SELECT RAISE(IGNORE); END",()=>settle(resources[0],1),emptyR);
    fault(resources[0],"CREATE TRIGGER fault AFTER INSERT ON settled BEGIN UPDATE settled SET digest=zeroblob(32); END",()=>settle(resources[0],1),emptyR);
    const receipts=resources.map((r,i)=>settle(r,i+1));
    assert.deepEqual(settle(resources[0],1),receipts[0]);
    assert.throws(()=>publish(publisher,receipts.slice(0,2)));
    assert.throws(()=>publish(publisher,[receipts[0],receipts[0],receipts[2]]));
    const forged=receipts.map(r=>({i:r.i,sig:Buffer.from(r.sig)}));forged[1].sig[0]^=1;
    assert.throws(()=>publish(publisher,forged));
    const emptyP=()=>assert.equal(publisher.prepare('SELECT count(*) c FROM outbox').get().c,0);
    emptyP();assert.equal(delivery(publisher),null);
    fault(publisher,"CREATE TRIGGER fault BEFORE INSERT ON outbox BEGIN SELECT RAISE(IGNORE); END",()=>publish(publisher,receipts),emptyP);
    fault(publisher,"CREATE TRIGGER fault AFTER INSERT ON outbox BEGIN UPDATE outbox SET payload=x'00'; END",()=>publish(publisher,receipts),emptyP);
    assert(publish(publisher,receipts));assert(!publish(publisher,receipts.slice().reverse()));
    const reopened=open(join(root,'out'));
    try{
      assert.deepEqual(recover(reopened).evidence,evidence(receipts));
      const bad=Buffer.from(evidence(receipts));bad[0]^=1;
      reopened.prepare('UPDATE outbox SET evidence=?').run(bad);assert.throws(()=>recover(reopened));assert.throws(()=>publish(reopened,receipts));
      reopened.prepare('UPDATE outbox SET evidence=?').run(evidence(receipts));
      assert.deepEqual(recover(reopened).evidence,evidence(receipts));
    }finally{reopened.close()}
    const row=delivery(publisher);
    assert.throws(()=>consume(subscriber,{...row,payload:Buffer.from('wrong')}));
    assert.throws(()=>consume(subscriber,{...row,signature:Buffer.alloc(64)}));
    assert.throws(()=>consume(subscriber,{...row,evidence:Buffer.alloc(192)}));
    const wrongKey=sign(null,publicationMessage(row.evidence),key(1));assert.throws(()=>consume(subscriber,{...row,signature:wrongKey}));
    publisher.exec('BEGIN IMMEDIATE');try{assert.throws(()=>delivery(publisher))}finally{publisher.exec('ROLLBACK')}
    const emptyS=()=>{assert.equal(subscriber.prepare('SELECT count FROM effect').get().count,0);assert.equal(subscriber.prepare('SELECT count(*) c FROM dedup').get().c,0)};
    fault(subscriber,"CREATE TRIGGER fault BEFORE INSERT ON dedup BEGIN SELECT RAISE(IGNORE); END",()=>consume(subscriber,row),emptyS);
    fault(subscriber,"CREATE TRIGGER fault AFTER INSERT ON dedup BEGIN UPDATE dedup SET digest=zeroblob(32); END",()=>consume(subscriber,row),emptyS);
    const child=spawnSync(process.execPath,[...process.execArgv,fileURLToPath(import.meta.url),'subscriber-crash',subpath,JSON.stringify(Object.fromEntries(Object.entries(row).map(([k,v])=>[k,v.toString('hex')])))],{encoding:'utf8',timeout:10000});
    assert.ifError(child.error);assert.equal(child.signal,'SIGKILL',child.stderr);
    assert(!consume(subscriber,row));
    console.log('THEATRE_AUTHENTICATED_DELIVERY_PASS wrong_key=1 forged=1 bad_evidence=1 uncommitted=1 guest_atto=0');
    assert.equal(subscriber.prepare('SELECT count FROM effect').get().count,1);
    assert.equal(subscriber.prepare('SELECT count(*) c FROM dedup').get().c,1);
    console.log('THEATRE_SETTLEMENT_RECOVERY_PASS wrong_owner=1 corrupt_evidence=1 reopen=1 guest_atto=0');
    console.log('THEATRE_SETTLED_OUTBOX_PASS participants=3 write_faults=6 crash_after_effect=1 duplicate_effect=0 guest_atto=0');
  }finally{for(const db of [...resources,publisher,subscriber])db.close();rmSync(root,{recursive:true,force:true})}
}
