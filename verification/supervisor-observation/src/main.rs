//! Original standalone public Wasmtime reference; not an Atto compiler guest.
use wasmtime::{Engine, Module, Store, Instance};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::default();
    let module = Module::new(&engine, include_str!("admission.wat"))?;
    let mut store = Store::new(&engine, ());
    let instance = Instance::new(&mut store, &module, &[])?;
    let admit = instance.get_typed_func::<(i32,i32,i32,i32,i64,i64),i32>(&mut store, "admit")?;
    let values = [0u64,1,2,(1<<53)-1,1<<53,(1<<53)+1,(1<<63)-1,1<<63,u64::MAX];
    let mut counts = [0usize;3];
    for auth in 0..2 { for identity in 0..2 { for current in 0..5 { for report in 0..5 {
        for (i,&previous) in values.iter().enumerate() {
            for (j,&sequence) in values.iter().enumerate() {
                let expected = if auth==0 || identity==0 || j==0 {0}
                    else if i==j && current==report && current>=2 {2}
                    else if j>i && ((current==1 && report>=2)||(current==2 && report>=3)) {1}
                    else {0};
                let actual = admit.call(&mut store,(auth,identity,current,report,previous as i64,sequence as i64))?;
                assert_eq!(actual,expected);
                counts[actual as usize]+=1;
            }
        }
    }}}}
    println!("Wasmtime reference: {} cases, {} advances, {} replays, {} rejects",counts.iter().sum::<usize>(),counts[1],counts[2],counts[0]);
    Ok(())
}
