//! Trusted direct-child experiment. No arbitrary compiler execution or sandbox claim.
//! The only executable is this integration test binary in an isolated temporary cwd.
#![cfg(unix)]

use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const CAP: usize = 1024;
const MODE: &str = "ATTO_WORKER_PREVIEW_FIXTURE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Exited(i32),
    Signalled,
    OutputLimit,
    TimedOut,
    Cancelled,
}

#[derive(Debug)]
struct Report {
    outcome: Outcome,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn drain(mut reader: impl Read, overflow: Arc<AtomicBool>) -> io::Result<Vec<u8>> {
    let mut captured = Vec::with_capacity(CAP);
    let mut chunk = [0; 1024];
    loop {
        let n = match reader.read(&mut chunk) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if n == 0 {
            return Ok(captured);
        }
        let keep = n.min(CAP - captured.len());
        captured.extend_from_slice(&chunk[..keep]);
        if keep != n {
            overflow.store(true, Ordering::Release);
        }
    }
}

fn run_fixture(
    cwd: &Path,
    mode: &str,
    deadline: Duration,
    cancel_after: Option<Duration>,
) -> io::Result<Report> {
    let executable = std::env::current_exe()?;
    let cwd = cwd.canonicalize()?;
    let mut child = Command::new(executable)
        .args(["--exact", "worker_fixture", "--nocapture"])
        .current_dir(&cwd)
        .env_clear()
        .env(MODE, mode)
        .env("ATTO_EXPECT_CWD", &cwd)
        .env("ATTO_LITERAL", "space value ; $(literal)")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let overflow = Arc::new(AtomicBool::new(false));
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let out_flag = Arc::clone(&overflow);
    let err_flag = Arc::clone(&overflow);
    let out = thread::spawn(move || drain(stdout, out_flag));
    let err = thread::spawn(move || drain(stderr, err_flag));
    let start = Instant::now();

    let status = loop {
        let elapsed = start.elapsed();
        let reason = if overflow.load(Ordering::Acquire) {
            Some(Outcome::OutputLimit)
        } else if cancel_after.is_some_and(|delay| elapsed >= delay) {
            Some(Outcome::Cancelled)
        } else if elapsed >= deadline {
            Some(Outcome::TimedOut)
        } else {
            None
        };

        match child.try_wait() {
            Ok(Some(status)) => break Ok((status, reason)),
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e);
            }
        }
        if let Some(reason) = reason {
            // Reap the direct child before returning the synthetic worker slot.
            // If kill races with natural exit, wait still obtains the status.
            match child.kill() {
                Ok(()) => break child.wait().map(|status| (status, Some(reason))),
                Err(e) => match child.try_wait() {
                    Ok(Some(status)) => break Ok((status, Some(reason))),
                    _ => break Err(e),
                },
            }
        }
        thread::sleep(Duration::from_millis(5));
    };

    // The fixture never spawns descendants. Real compilers require platform
    // process-tree containment and bounded pipe retirement before this pattern
    // is eligible for production use. On an uncertain kill/wait failure, do not
    // join potentially live pipe readers or report that capacity was retired.
    let (status, reason) = status?;
    let stdout = out.join().map_err(|_| io::Error::other("stdout reader panicked"))??;
    let stderr = err.join().map_err(|_| io::Error::other("stderr reader panicked"))??;
    let outcome = if overflow.load(Ordering::Acquire) {
        Outcome::OutputLimit
    } else if let Some(reason) = reason {
        reason
    } else if let Some(code) = status.code() {
        Outcome::Exited(code)
    } else {
        Outcome::Signalled
    };
    Ok(Report { outcome, stdout, stderr })
}

// Executed normally as a no-op; child mode is set only by run_fixture.
#[test]
fn worker_fixture() {
    let Ok(mode) = std::env::var(MODE) else { return };
    match mode.as_str() {
        "literal" => {
            assert_eq!(std::env::args().skip(1).collect::<Vec<_>>(), ["--exact", "worker_fixture", "--nocapture"]);
            assert_eq!(std::env::var("ATTO_LITERAL").unwrap(), "space value ; $(literal)");
            assert!(std::env::var_os("PATH").is_none());
            assert_eq!(std::env::current_dir().unwrap().canonicalize().unwrap(), std::path::PathBuf::from(std::env::var_os("ATTO_EXPECT_CWD").unwrap()));
            println!("literal-ok");
        }
        "exit" => std::process::exit(7),
        "stdout" => {
            std::io::stdout().write_all(&[b'x'; 8192]).unwrap();
            std::io::stdout().flush().unwrap();
            thread::sleep(Duration::from_secs(10));
        }
        "stderr" => {
            std::io::stderr().write_all(&[b'y'; 8192]).unwrap();
            std::io::stderr().flush().unwrap();
            thread::sleep(Duration::from_secs(10));
        }
        "sleep" => thread::sleep(Duration::from_secs(10)),
        _ => panic!("unknown fixture"),
    }
}

fn run(mode: &str, deadline: Duration, cancel: Option<Duration>) -> Report {
    let root = tempfile::tempdir().unwrap();
    run_fixture(root.path(), mode, deadline, cancel).unwrap()
}

#[test]
fn explicit_arguments_environment_and_cwd() {
    let report = run("literal", Duration::from_secs(3), None);
    assert_eq!(report.outcome, Outcome::Exited(0));
    assert!(String::from_utf8_lossy(&report.stdout).contains("literal-ok"));
}

#[test]
fn nonzero_exit_remains_failure() {
    assert_eq!(run("exit", Duration::from_secs(3), None).outcome, Outcome::Exited(7));
}

#[test]
fn stdout_capture_is_bounded() {
    let report = run("stdout", Duration::from_secs(3), None);
    assert_eq!(report.outcome, Outcome::OutputLimit);
    assert_eq!(report.stdout.len(), CAP);
    assert!(report.stderr.len() <= CAP);
}

#[test]
fn stderr_capture_is_bounded() {
    let report = run("stderr", Duration::from_secs(3), None);
    assert_eq!(report.outcome, Outcome::OutputLimit);
    assert_eq!(report.stderr.len(), CAP);
    assert!(report.stdout.len() <= CAP);
}

#[test]
fn timeout_requires_direct_child_retirement() {
    assert_eq!(run("sleep", Duration::from_millis(80), None).outcome, Outcome::TimedOut);
}

#[test]
fn cancellation_requires_direct_child_retirement() {
    assert_eq!(run("sleep", Duration::from_secs(3), Some(Duration::from_millis(80))).outcome, Outcome::Cancelled);
}
