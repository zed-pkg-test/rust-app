// Shared exact-integer integration fixtures; actual emitted scalar guests, not f64 or actors.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdtempSync,writeFileSync,readFileSync,rmSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
const [backend,rootArg]=process.argv.slice(2);
assert.ok(['js','rust-wasm','forge','llvm'].includes(backend) && rootArg, 'usage: node reference/rk4-rational-compiled-guests-v1.mjs js|rust-wasm|forge|llvm COMPILER_ROOT');
const root=resolve(rootArg);
const work=mkdtempSync(join(tmpdir(),'atto-rk4-'));
const cases=[[0,1],[1,1],[1,2],[1,4],[2,3],[3,4],[5,8],[7,16],[15,16],[16,16],[1,32]];
const digest=createHash('sha256');
let compiled=0, controls=0;
const compiler=backend==='js' ? await import(pathToFileURL(join(root,'src/program-v2.mjs')).href) : null;
function source(p,q,kind,mutant=false){
 const expr=kind==='euler'?'q - p': '24 * q2 * q2 '+(mutant?'+':'-')+' 24 * p * q2 * q + 12 * p2 * q2 - 4 * p2 * p * q + p2 * p2';
 return 'pub fnc main(): int { val int p = '+p+'; val int q = '+q+'; val int p2 = p * p; val int q2 = q * q; return '+expr+'; }\n';
}
function oracle(p0,q0,kind){
 const p=BigInt(p0),q=BigInt(q0);
 if(kind==='euler')return q-p;
 // Independent exact recurrence for the numerator of 24*q^4 times the truncated exponential.
 let total=0n,factorial=1n,power=1n;
 for(let k=0n;k<=4n;k++){
   if(k>0n){factorial*=k;power*=-p;}
   total+=(24n/factorial)*power*q**(4n-k);
 }
 return total;
}
async function execute(src){
 digest.update(src);
 if(backend==='js'){
   const esm=compiler.compileAttoScalarV1(src);
   assert.equal(compiler.compileAttoScalarV1(src),esm,'nondeterministic compiler emission');
   const guest=await import('data:text/javascript;base64,'+Buffer.from(esm).toString('base64'));
   return guest.main();
 }
 if(backend==='llvm'){
   const input=join(work,'guest.atto'),ir=join(work,'guest.ll'),driver=join(work,'driver.c');
   writeFileSync(input,src);rmSync(ir,{force:true});
   function invoke(exe,args){
     const r=spawnSync(exe,args,{encoding:'utf8',timeout:60000,maxBuffer:8*1024*1024});
     assert.ifError(r.error);assert.equal(r.signal,null);assert.equal(r.status,0,r.stderr);return r;
   }
   const cli=join(root,'target/debug/atto-llvm');
   invoke(cli,[input,'-o',ir,'--emit-llvm']);
   const original=readFileSync(ir,'utf8');
   // Rename only the process wrapper and add a full-width result observer.
   assert.equal([...original.matchAll(/^define i32 @main\(\)/gm)].length,1);
   const wrappers=[...original.matchAll(/^define i32 @main\(\) \{\nentry:\n  %answer = call i64 @(atto_func_[0-9]+)\(\)\n/gm)];
   assert.equal(wrappers.length,1,'expected native Rust LLVM process wrapper ABI');
   const symbol=wrappers[0][1];
   assert.equal([...original.matchAll(new RegExp('^define internal i64 @'+symbol+'\\(\\)','gm'))].length,1,'expected full-width guest definition');
   writeFileSync(ir,original.replace(/^define i32 @main\(\)/m,'define i32 @atto_original_process_main()')+'\ndefine i64 @atto_test_entry() {\nentry:\n %result = call i64 @'+symbol+'()\n ret i64 %result\n}\n');
   writeFileSync(driver,'#include <stdint.h>\n#include <inttypes.h>\n#include <stdio.h>\nextern int64_t atto_test_entry(void);\nint main(void){printf("%" PRId64 "\\n",atto_test_entry());return 0;}\n');
   let first;
   for(const opt of ['-O0','-O2']){
     const binary=join(work,'llvm-guest'+opt);rmSync(binary,{force:true});
     invoke('clang',['-Wno-override-module',opt,ir,driver,'-o',binary]);
     const run=invoke(binary,[]);
     assert.equal(run.stderr,'');assert.match(run.stdout,/^-?(?:0|[1-9][0-9]*)\n$/);
     const value=BigInt(run.stdout.trim());
     if(first===undefined)first=value;else assert.equal(value,first,'optimization-dependent LLVM result');
   }
   return first;
 }
 if(backend==='forge'){
   const input=join(work,'guest.atto'),cpp=join(work,'guest.cpp');
   writeFileSync(input,src);rmSync(cpp,{force:true});
   function invoke(exe,args){
     const r=spawnSync(exe,args,{encoding:'utf8',timeout:60000,maxBuffer:1048576});
     assert.ifError(r.error);assert.equal(r.signal,null);assert.equal(r.status,0,r.stderr);return r;
   }
   invoke(join(root,'build/forge_scalar'),[input,'-o',cpp]);
   let first;
   for(const opt of ['-O0','-O2']){
     const binary=join(work,'guest'+opt);rmSync(binary,{force:true});
     invoke('c++',['-std=c++20',opt,'-I'+join(root,'include'),cpp,'-o',binary]);
     const run=invoke(binary,[]);
     assert.equal(run.stderr,'');assert.match(run.stdout,/^-?(?:0|[1-9][0-9]*)\n$/);
     const value=BigInt(run.stdout.trim());
     if(first===undefined)first=value;else assert.equal(value,first,'optimization-dependent result');
   }
   return first;
 }
 const input=join(work,'guest.atto'),out=join(work,'guest.wasm');
 writeFileSync(input,src);rmSync(out,{force:true});
 const cli=join(root,'target/debug/attoc');
 const r=spawnSync(cli,[input,'-o',out],{encoding:'utf8',timeout:30000});
 assert.ifError(r.error);assert.equal(r.signal,null);assert.equal(r.status,0,r.stderr);
 const bytes=readFileSync(out);assert.ok(WebAssembly.validate(bytes));
 const m=new WebAssembly.Module(bytes);assert.deepEqual(WebAssembly.Module.imports(m),[]);
 const inst=new WebAssembly.Instance(m,{});
 const result=inst.exports.main();
 if(inst.exports.panic_code)assert.equal(inst.exports.panic_code.value,0);
 return result;
}
try{
 for(const [p,q] of cases)for(const kind of ['euler','rk4']){
   const value=await execute(source(p,q,kind));
   assert.equal(value,oracle(p,q,kind),kind+' '+p+'/'+q);
   compiled++;
 }
 const bad=await execute(source(1,2,'rk4',true));
 assert.notEqual(bad,oracle(1,2,'rk4'),'wrong-coefficient control survived');controls++;
 console.log(JSON.stringify({scope:'COMPILED_SCALAR_GUEST_ONLY',backend,compiled,controls,sourceDigest:digest.digest('hex')}));
}finally{rmSync(work,{recursive:true,force:true})}
