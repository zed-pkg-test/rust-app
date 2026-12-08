//! Original standalone Cranelift-generated native scalar admission reference.
use cranelift_codegen::ir::{AbiParam, InstBuilder, condcodes::IntCC, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module, default_libcall_names};

fn main() {
    let mut module = JITModule::new(JITBuilder::new(default_libcall_names()).unwrap());
    let mut ctx = module.make_context();
    for _ in 0..6 { ctx.func.signature.params.push(AbiParam::new(types::I64)); }
    ctx.func.signature.returns.push(AbiParam::new(types::I64));
    let id = module.declare_function("admit", Linkage::Local, &ctx.func.signature).unwrap();
    let frontend_config = module.target_config();
    let mut builder_ctx = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
    let block = b.create_block();
    b.append_block_params_for_function_params(block);
    b.switch_to_block(block);
    b.seal_block(block);
    let [auth, same, current, report, previous, sequence]: [_; 6] =
        b.block_params(block).try_into().unwrap();
    let a = b.ins().icmp_imm_u(IntCC::Equal, auth, 1);
    let s = b.ins().icmp_imm_u(IntCC::Equal, same, 1);
    let nonzero = b.ins().icmp_imm_u(IntCC::NotEqual, sequence, 0);
    let trusted = b.ins().band(a, s);
    let trusted = b.ins().band(trusted, nonzero);
    let accepted = b.ins().icmp_imm_u(IntCC::Equal, current, 1);
    let running = b.ins().icmp_imm_u(IntCC::Equal, current, 2);
    let report_running = b.ins().icmp_imm_u(IntCC::Equal, report, 2);
    let report_converged = b.ins().icmp_imm_u(IntCC::Equal, report, 3);
    let report_failed = b.ins().icmp_imm_u(IntCC::Equal, report, 4);
    let terminal = b.ins().bor(report_converged, report_failed);
    let report_valid = b.ins().bor(report_running, terminal);
    let from_accepted = b.ins().band(accepted, report_valid);
    let from_running = b.ins().band(running, terminal);
    let legal = b.ins().bor(from_accepted, from_running);
    let newer = b.ins().icmp(IntCC::UnsignedGreaterThan, sequence, previous);
    let advance = b.ins().band(legal, newer);
    let same_sequence = b.ins().icmp(IntCC::Equal, sequence, previous);
    let same_state = b.ins().icmp(IntCC::Equal, current, report);
    let replay = b.ins().band(same_sequence, same_state);
    let replay = b.ins().band(replay, report_valid);
    let zero = b.ins().iconst(types::I64, 0);
    let one = b.ins().iconst(types::I64, 1);
    let two = b.ins().iconst(types::I64, 2);
    let decision = b.ins().select(advance, one, zero);
    let decision = b.ins().select(replay, two, decision);
    let decision = b.ins().select(trusted, decision, zero);
    b.ins().return_(&[decision]);
    b.finalize(frontend_config);
    module.define_function(id, &mut ctx).unwrap();
    module.finalize_definitions().unwrap();
    // The JIT module owns the live code and the emitted signature is six
    // i64 arguments and one i64 result using the native module calling convention.
    let code: extern "C" fn(u64,u64,u64,u64,u64,u64)->u64 =
        unsafe { std::mem::transmute(module.get_finalized_function(id)) };
    let values = [0, 1, 2, (1u64<<53)-1, 1u64<<53, (1u64<<53)+1, (1u64<<63)-1, 1u64<<63, u64::MAX];
    let mut counts = [0usize;3];
    for auth in 0..2 { for same in 0..2 { for a in 0..5 { for b in 0..5 {
        for (i,&previous) in values.iter().enumerate() {
            for (j,&sequence) in values.iter().enumerate() {
                let expected = if auth==0 || same==0 || j==0 { 0 }
                    else if i==j && a==b && a>=2 { 2 }
                    else if j>i && ((a==1 && b>=2)||(a==2 && b>=3)) { 1 }
                    else { 0 };
                let actual = code(auth,same,a,b,previous,sequence);
                assert_eq!(actual,expected);
                counts[actual as usize]+=1;
            }
        }
    }}}}
    println!("Cranelift native reference: {} cases, {} advances, {} replays, {} rejects",
        counts.iter().sum::<usize>(),counts[1],counts[2],counts[0]);
}
