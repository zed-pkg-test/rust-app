use std::{env, fs, io, path::{Path, PathBuf}, process::{Command, ExitStatus}, thread, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use std::os::unix::process::ExitStatusExt;
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
fn make_temp() -> io::Result<Temp> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_nanos();
    let p = env::temp_dir().join(format!("atto-lifecycle-{}-{stamp}", std::process::id()));
    fs::create_dir(&p)?;
    Ok(Temp(p))
}
fn run_bounded(cmd: &mut Command, seconds: u64) -> io::Result<ExitStatus> {
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if start.elapsed() < Duration::from_secs(seconds) => thread::sleep(Duration::from_millis(10)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result.err().unwrap_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "child timed out")));
            }
        }
    }
}
fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 3, "usage: runner HEADER TEST");
    let header = fs::read_to_string(Path::new(&args[1]))?;
    let test = fs::read(Path::new(&args[2]))?;
    let mutants = [
        ("ignore-seal", "if (sealed_) return std::nullopt;", "(void)sealed_;"),
        ("zero-usage-drain", "sealed_ && active_ == 0", "sealed_ && used_ == Counts{}"),
        ("miss-refund-count", "--active_;", "(void)active_;"),
    ];
    for (name, old, new) in mutants {
        assert_eq!(header.matches(old).count(), 1, "ambiguous anchor {name}");
        let temp = make_temp()?;
        fs::write(temp.0.join("MultiPoolReservationLedgerV1.hpp"), header.replacen(old, new, 1))?;
        fs::write(temp.0.join("test.cpp"), &test)?;
        let status = run_bounded(Command::new("g++").current_dir(&temp.0).args(["-std=c++20", "-O2", "-Wall", "-Wextra", "-Werror", "-pthread", "test.cpp", "-o", "test"]), 30)?;
        assert!(status.success(), "mutation compilation failed: {name}: {status}");
        let result = run_bounded(Command::new(temp.0.join("test")).current_dir(&temp.0), 15)?;
        assert_eq!(result.signal(), Some(6), "expected SIGABRT: {name}: {result}");
        println!("LEDGER_LIFECYCLE_MUTANT_DETECTED {name}");
    }
    println!("LEDGER_LIFECYCLE_MUTATION_PASS mutants=3");
    Ok(())
}
