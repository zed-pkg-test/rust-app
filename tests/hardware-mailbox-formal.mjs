// Data-independent one-step inductive model and implementation-linked bounded SAT.
import {mkdtempSync,readFileSync,writeFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
function proveRing(cap,fault=null){
  let transitions=0;
  for(let head=0;head<cap;head++)for(let count=0;count<=cap;count++){
    const tail=(head+count)%cap;
    // Distinct symbolic labels; no transition inspects payload bits.
    const storage=Array.from({length:cap},(_,i)=>'stale'+i);
    const queue=Array.from({length:count},(_,i)=>'live'+i);
    for(let i=0;i<count;i++)storage[(head+i)%cap]=queue[i];
    for(const rst of [false,true])for(const valid of [false,true])for(const ready of [false,true]){
      const ov=!rst&&count>0, pop=ov&&ready;
      const ir=!rst&&(count<cap||(fault!=='no-replacement'&&pop)), put=ir&&valid;
      const out=ov?storage[fault==='wrong-head'?tail:head]:null;
      const qv=!rst&&queue.length>0, qp=qv&&ready, qr=!rst&&(queue.length<cap||qp);
      const fail=why=>{throw Error('RING_INVARIANT '+why+' cap='+cap+' head='+head+' count='+count);};
      if(ov!==qv||ir!==qr||out!==(qv?queue[0]:null))fail('interface');
      let h=head,t=tail,n=count;const mem=storage.slice(),q=queue.slice();
      if(rst){h=0;t=0;n=fault==='reset-count'?count:0;q.length=0;}
      else{
        if(pop){h=(head+1)%cap;n--;}
        if(put){mem[tail]='incoming';t=fault==='tail-no-wrap'?tail+1:(tail+1)%cap;n++;}
        if(qp)q.shift();
        if(qr&&valid)q.push('incoming');
      }
      if(n!==q.length||n<0||n>cap||h<0||h>=cap||t<0||t>=cap||t!==(h+n)%cap)fail('geometry');
      for(let i=0;i<n;i++)if(mem[(h+i)%cap]!==q[i])fail('payload order');
      if(!rst&&ov&&!ready&&mem[h]!==out)fail('stalled output changed');
      transitions++;
    }
  }
  return transitions;
}
function modelSuite(){
  const capacities=[...Array.from({length:32},(_,i)=>i+1),63,64];
  let transitions=0;
  for(const c of capacities)transitions+=proveRing(c);
  let mutations=0;
  for(const fault of ['no-replacement','wrong-head','reset-count','tail-no-wrap']){
    let detected=false;
    try{proveRing(3,fault);}catch(e){if(!String(e.message).startsWith('RING_INVARIANT '))throw e;detected=true;}
    if(!detected)throw Error('surviving mutant '+fault);
    mutations++;
  }
  return {capacities:capacities.length,transitions,mutations};
}
function harness(c,w){
  // Reference uses a shift queue, not a circular buffer or DUT pointers.
  return `module formal_top(input clk,rst,in_valid,out_ready,input [${w-1}:0] in_data,output ok);
    wire ir,ov; wire [${w-1}:0] od;
    atto_fifo #(.CAPACITY(${c}),.DATA_WIDTH(${w})) dut(.clk(clk),.rst(rst),.in_valid(in_valid),.out_ready(out_ready),.in_data(in_data),.in_ready(ir),.out_valid(ov),.out_data(od));
    reg [${Math.ceil(Math.log2(c+1))-1}:0] count;
    reg [${w-1}:0] slots [0:${c-1}];
    wire qv=!rst && count!=0;
    wire pop=qv && out_ready;
    wire qr=!rst && (count<${c} || pop);
    wire put=qr && in_valid;
    wire [${w-1}:0] qd=qv ? slots[0] : ${w}'d0;
    assign ok=(count<=${c}) && ir==qr && ov==qv && od==qd;
    integer i;
    always @(posedge clk) begin
      if(rst) count<=0;
      else begin
        case ({put,pop})
          2'b10: count<=count+1'b1;
          2'b01: count<=count-1'b1;
          default: count<=count;
        endcase
        for(i=0;i<${c};i=i+1) begin
          if(put && i==count-pop) slots[i]<=in_data;
          else if(pop && i<${c-1}) slots[i]<=slots[i+1];
        end
      end
    end
  endmodule
  `;
}
console.log('MAILBOX_INDUCTIVE_MODEL_PASS '+JSON.stringify(modelSuite()));
if(process.argv.length>3||(process.argv[2]&&process.argv[2]!=='--model-only'))throw Error('usage: node tests/hardware-mailbox-formal.mjs [--model-only]');
if(process.argv[2]!=='--model-only'){
  const dir=mkdtempSync(join(tmpdir(),'atto-mailbox-formal-'));
  const rtl=readFileSync(fileURLToPath(new URL('../rtl/atto_fifo.sv',import.meta.url)),'utf8');
  function sat(c,w,mutant=null){
    const mutations={
      'wrong-head': ['storage[head] :','storage[tail] :'],
      'head-no-wrap': ['head <= head == LAST ? 0 : head + 1\'b1;','head <= head + 1\'b1;']
    };
    if(mutant&&!Object.hasOwn(mutations,mutant))throw Error('unknown mutation');
    const source=mutant?rtl.replace(...mutations[mutant]):rtl;
    if(mutant&&source===rtl)throw Error('mutation target absent');
    writeFileSync(join(dir,'dut.sv'),source);
    writeFileSync(join(dir,'formal.sv'),harness(c,w));
    const depth=2*c+6;
    // Reset is asserted at the first symbolic step; subsequent inputs are free.
    // The first step precedes the reset clock edge, so assertions start at step 2.
    // Check original RTL before mapping. Non-power-of-two memory mappings
    // leave unused address branches undriven; model each as a free formal
    // value, not zero. The interface proof must hold for every such value.
    const script='read_verilog -sv dut.sv formal.sv; hierarchy -check -top formal_top; proc; flatten; check -assert; memory_map; setundef -undriven -anyseq; opt -keepdc; dffunmap; check -assert; sat -seq '+depth+' -set-at 1 rst 1 -prove-skip 1 -prove ok 1 '+(mutant?'-falsify':'-verify');
    const res=spawnSync('yosys',['-Q','-T','-p',script],{cwd:dir,encoding:'utf8',timeout:120000,maxBuffer:16*1024*1024});
    const log=(res.stdout??'')+(res.stderr??'');
    const marker=mutant?'model found: FAIL':'no model found: SUCCESS';
    if(res.error||res.status!==0||!log.includes(marker))throw Error('SAT evidence missing: '+(res.error?.message??log));
    console.log('MAILBOX_BOUNDED_SAT '+JSON.stringify({capacity:c,width:w,depth,mutant,result:mutant?'COUNTEREXAMPLE':'PASS'}));
  }
  try{
    for(const c of [1,2,3,4])for(const w of [1,8])sat(c,w);
    sat(3,8,'wrong-head');
    sat(3,8,'head-no-wrap');
  }finally{rmSync(dir,{recursive:true,force:true});}
}
