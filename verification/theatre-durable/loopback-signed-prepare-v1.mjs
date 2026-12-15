// Multi-process LOOPBACK host witness, not a production Proxy or Raft transport.
// Requests are signed by the enrolled fixture Director and bound to the exact plan and participant; public fixture keys only.
import assert from 'node:assert/strict';
import {createPrivateKey,createPublicKey,sign,verify} from 'node:crypto';
import {DatabaseSync} from 'node:sqlite';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createServer,createConnection} from 'node:net';
import {createInterface} from 'node:readline';
import {mkdtempSync,rmSync,existsSync,openSync,closeSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {plan,complete} from './transaction-binding-v1.mjs';
const fill=(n,v)=>Buffer.alloc(n,v);
const parts=[1,2,3].map(i=>({id:fill(16,i),epoch:i===1?1n:i===2?9007199254740993n:18446744073709551615n,intent:fill(32,i+10)}));
const domain=fill(16,1),tenant=fill(16,2),tx=fill(16,3),digest=plan(domain,tenant,tx,parts);
const key=i=>createPrivateKey({key:Buffer.concat([Buffer.from('302e020100300506032b657004220420','hex'),fill(32,i)]),format:'der',type:'pkcs8'});
const pub=i=>createPublicKey(key(i));
const epochBytes=p=>{const b=Buffer.alloc(8);b.writeBigUInt64BE(p.epoch);return b};
const msg=(h,p)=>Buffer.concat([Buffer.from('atto-tx-prepare-receipt-v1\0'),h,p.id,epochBytes(p),p.intent]);
const director=key(99),directorPub=createPublicKey(director);
const requestBody=p=>Buffer.concat([tx,epochBytes(p),p.id,digest]);
const requestMessage=b=>Buffer.concat([Buffer.from('atto-theatre-prepare-request-fixture-v1\0'),b]);
const request=p=>{const b=requestBody(p);return Buffer.concat([b,sign(null,requestMessage(b),director)])};
const frameSize=72+64;
function validRequest(frame,p){
    return frame.length===frameSize&&frame.subarray(0,72).equals(requestBody(p))&&
        verify(null,requestMessage(frame.subarray(0,72)),directorPub,frame.subarray(72));
}
const equal=(a,b)=>Buffer.from(a).equals(b);
function worker(path,i,provision,drop){
    const p=parts[i-1],k=key(i),pk=pub(i).export({format:'der',type:'spki'});
    if(provision){const fd=openSync(path,'wx',0o600);closeSync(fd)}
    else if(!existsSync(path))throw Error('missing durable store');
    const db=new DatabaseSync(path);
    db.exec('PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA busy_timeout=3000');
    assert.equal(db.prepare('PRAGMA journal_mode').get().journal_mode,'wal');
    assert.equal(db.prepare('PRAGMA synchronous').get().synchronous,2);
    if(provision){
        db.exec('BEGIN IMMEDIATE; CREATE TABLE owner(slot INTEGER PRIMARY KEY CHECK(slot=1), id BLOB NOT NULL CHECK(length(id)=16), epoch BLOB NOT NULL CHECK(length(epoch)=8), pk BLOB NOT NULL) STRICT; CREATE TABLE prepared(domain BLOB PRIMARY KEY CHECK(length(domain)=16), digest BLOB NOT NULL CHECK(length(digest)=32), intent BLOB NOT NULL CHECK(length(intent)=32)) STRICT;');
        db.prepare('INSERT INTO owner VALUES(1,?,?,?)').run(p.id,epochBytes(p),pk);db.exec('COMMIT');
    }
    function checkOwner(){
        const row=db.prepare("SELECT CASE WHEN typeof(id)='blob' AND length(id)=16 THEN id END AS id, CASE WHEN typeof(epoch)='blob' AND length(epoch)=8 THEN epoch END AS epoch, CASE WHEN typeof(pk)='blob' AND length(pk)=44 THEN pk END AS pk FROM owner WHERE slot=1").get();
        assert(row&&row.id&&row.epoch&&row.pk&&equal(row.id,p.id)&&equal(row.epoch,epochBytes(p))&&equal(row.pk,pk));
    }
    checkOwner();
    const server=createServer({allowHalfOpen:true},socket=>{
        let frame=Buffer.alloc(0);
        socket.setTimeout(3000,()=>socket.destroy());
        socket.on('error',()=>socket.destroy());
        socket.on('data',b=>{
            if(frame.length+b.length>frameSize){socket.destroy();return}
            frame=Buffer.concat([frame,b]);
        });
        socket.on('end',()=>{
            if(!validRequest(frame,p)){socket.end();return}
            try{
                db.exec('BEGIN IMMEDIATE');checkOwner();
                const read=()=>db.prepare("SELECT CASE WHEN typeof(digest)='blob' AND length(digest)=32 THEN digest END AS digest, CASE WHEN typeof(intent)='blob' AND length(intent)=32 THEN intent END AS intent FROM prepared WHERE domain=?").get(domain);
                const prior=read();
                if(prior){if(!equal(prior.digest,digest)||!equal(prior.intent,p.intent))throw Error('scope collision')}
                else if(db.prepare('INSERT INTO prepared VALUES(?,?,?)').run(domain,digest,p.intent).changes!==1)throw Error('prepare insert ignored');
                checkOwner();const stored=read();
                if(!stored||!stored.digest||!stored.intent||!equal(stored.digest,digest)||!equal(stored.intent,p.intent))throw Error('prepare readback mismatch');
                db.exec('COMMIT');
            }catch(e){if(db.isTransaction)db.exec('ROLLBACK');socket.destroy();return}
            // The injected crash is after the durable commit, before signing or reply.
            if(drop)process.kill(process.pid,'SIGKILL');
            socket.end(sign(null,msg(digest,p),k));
        });
    });
    server.listen(0,'127.0.0.1',()=>console.log('READY '+server.address().port));
}
const children=[];
async function launch(path,i,provision=false,drop=false){
    const child=spawn(process.execPath,[...process.execArgv,fileURLToPath(import.meta.url),'worker',path,String(i),String(+provision),String(+drop)],{stdio:['ignore','pipe','inherit']});
    children.push(child);
    const exit=once(child,'exit');
    const reader=createInterface({input:child.stdout});
    const port=await new Promise((resolve,reject)=>{
        const timer=setTimeout(()=>reject(Error('worker readiness timeout')),5000);
        const finish=(err,value)=>{clearTimeout(timer);err?reject(err):resolve(value)};
        reader.on('line',line=>{if(/^READY [0-9]+$/.test(line))finish(null,Number(line.slice(6)))});
        child.once('error',e=>finish(e));
        child.once('exit',()=>finish(Error('worker exited before readiness')));
    });
    reader.close();child.stdout.resume();
    return {child,exit,port};
}
async function exchange(port,frame,fragmented=false){
    return new Promise((resolve,reject)=>{
        const socket=createConnection({host:'127.0.0.1',port});let reply=Buffer.alloc(0),failed=false;
        socket.setTimeout(4000,()=>{failed=true;socket.destroy();reject(Error('exchange timeout'))});
        socket.on('connect',()=>{if(fragmented){socket.write(frame.subarray(0,7));socket.end(frame.subarray(7))}else socket.end(frame)});
        socket.on('data',b=>{if(reply.length+b.length>64){failed=true;socket.destroy();reject(Error('oversized reply'));return}reply=Buffer.concat([reply,b])});
        socket.on('error',e=>{if(e.code!=='ECONNRESET'){failed=true;reject(e)}});
        socket.on('close',()=>{if(!failed)resolve(reply)});
    });
}
function admission(receipts,h=digest,expected=parts){
    if(!complete(h,expected,receipts))return false;
    return receipts.every(r=>{
        const n=parts.findIndex(p=>p.id.equals(r.participant.id)&&p.epoch===r.participant.epoch);
        return n>=0&&r.signature.length===64&&verify(null,msg(h,r.participant),pub(n+1),r.signature);
    });
}
async function test(){
    const root=mkdtempSync(join(tmpdir(),'theatre-loopback-'));
    try{
        const paths=parts.map((_,i)=>join(root,'p'+i+'.sqlite'));
        let workers=await Promise.all(paths.map((p,i)=>launch(p,i+1,true,i===1)));
        // Suppressed and rewritten writes must not issue a signed TCP reply.
        const fault=new DatabaseSync(paths[0]);
        for(const ddl of [
            "CREATE TRIGGER injected BEFORE INSERT ON prepared BEGIN SELECT RAISE(IGNORE); END;",
            "CREATE TRIGGER injected AFTER INSERT ON prepared BEGIN UPDATE prepared SET intent=zeroblob(32); END;"
        ]){
            fault.exec(ddl);
            assert.equal((await exchange(workers[0].port,request(parts[0]))).length,0);
            assert.equal(fault.prepare('SELECT count(*) c FROM prepared').get().c,0);
            fault.exec('DROP TRIGGER injected;');
        }
        fault.close();
        const replies=await Promise.all(workers.map((w,i)=>exchange(w.port,request(parts[i]),true)));
        assert.equal(replies[0].length,64);assert.equal(replies[1].length,0);assert.equal(replies[2].length,64);
        const [code,signal]=await workers[1].exit;assert.equal(code,null);assert.equal(signal,'SIGKILL');
        const db=new DatabaseSync(paths[1],{readOnly:true});
        const persisted=db.prepare('SELECT digest,intent FROM prepared WHERE domain=?').get(domain);
        assert(persisted&&equal(persisted.digest,digest)&&equal(persisted.intent,parts[1].intent));db.close();
        const rs=parts.map((p,i)=>({planDigest:digest,participant:p,signature:replies[i]}));
        assert.equal(admission(rs),false);assert.equal(admission([rs[0],rs[2]]),false);
        workers[1]=await launch(paths[1],2);
        rs[1].signature=await exchange(workers[1].port,request(parts[1]));
        assert(admission(rs));assert(admission(rs.slice().reverse()));
        for(let i=0;i<3;i++)assert.deepEqual(await exchange(workers[i].port,request(parts[i])),rs[i].signature);
        const stale=Buffer.from(request(parts[1]));stale.writeBigUInt64BE(1n,16);
        assert.equal((await exchange(workers[1].port,stale)).length,0);
        const wrong=Buffer.from(request(parts[1]));wrong[0]^=1;
        assert.equal((await exchange(workers[1].port,wrong)).length,0);
        assert.equal((await exchange(workers[1].port,Buffer.alloc(frameSize-1))).length,0);
        assert.equal((await exchange(workers[1].port,Buffer.alloc(frameSize+1))).length,0);
        const forgedReq=Buffer.from(request(parts[1]));forgedReq[72]^=1;
        assert.equal((await exchange(workers[1].port,forgedReq)).length,0);
        assert.equal((await exchange(workers[1].port,request(parts[0]))).length,0);
        const altered=Buffer.from(request(parts[1]));altered[40]^=1;
        assert.equal((await exchange(workers[1].port,altered)).length,0);
        const unsigned=request(parts[1]).subarray(0,72);
        assert.equal((await exchange(workers[1].port,Buffer.concat([unsigned,sign(null,requestMessage(unsigned),key(2))]))).length,0);
        assert.deepEqual(await exchange(workers[1].port,request(parts[1])),rs[1].signature);
        console.log('THEATRE_AUTH_PREPARE_REQUEST_PASS forged=1 foreign_target=1 foreign_plan=1 wrong_authority=1 guest_atto=0');
        const foreign=plan(domain,tenant,fill(16,4),parts);
        assert.equal(admission(rs.map(r=>({...r,planDigest:foreign})),foreign),false);
        const forged=rs.map(r=>({...r}));forged[1].signature=Buffer.from(rs[1].signature);forged[1].signature[0]^=1;
        assert.equal(admission(forged),false);
        assert.equal(admission([rs[0],rs[0],rs[2]]),false);
        console.log('THEATRE_TCP_PREPARE_READBACK_PASS suppressed=1 rewritten=1 guest_atto=0');
        console.log('THEATRE_LOOPBACK_PREPARE_PASS participants=3 crash_after_commit=1 malformed=2 replay=3 guest_atto=0');
    }finally{
        await Promise.all(children.map(async c=>{if(c.exitCode===null&&c.signalCode===null){const e=once(c,'exit');c.kill('SIGKILL');await e}}));
        rmSync(root,{recursive:true,force:true});
    }
}
if(process.argv[2]==='worker')worker(process.argv[3],Number(process.argv[4]),process.argv[5]==='1',process.argv[6]==='1');
else await test();
