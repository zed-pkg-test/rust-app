//! Unix-only test harness for two synthetic outputs in a private temp root.
//! Not a production store: no untrusted paths, GC, remote receipts or real crashes.
#![cfg(unix)]
use fs2::FileExt;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Barrier};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Fault {
    None,
    BeforeRename,
    AfterRename,
}
type Bundle<'a> = [&'a [u8]; 2];
const NAMES: [&str; 2] = ["binary", "debug"];

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "bundle mismatch")
}

fn interrupted() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "injected interruption")
}

fn lock(root: &Path) -> io::Result<File> {
    let file = OpenOptions::new().read(true).write(true).create(true)
        .truncate(false).open(root.join("transaction.lock"))?;
    FileExt::lock_exclusive(&file)?;
    Ok(file)
}

fn sync_dir(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

fn write_sync(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn manifest(bundle: Bundle<'_>) -> String {
    NAMES.iter().zip(bundle).map(|(name, bytes)| {
        format!("{name} {} {:x}\n", bytes.len(), Sha256::digest(bytes))
    }).collect::<Vec<_>>().join("")
}

// The expected bytes are trusted test inputs, NOT a receipt read from the store.
fn verify(dir: &Path, expected: Bundle<'_>) -> io::Result<()> {
    if fs::read(dir.join("manifest"))? != manifest(expected).as_bytes() {
        return Err(invalid());
    }
    for (name, bytes) in NAMES.iter().zip(expected) {
        if fs::read(dir.join(name))? != bytes {
            return Err(invalid());
        }
    }
    if fs::read_dir(dir)?.count() != 3 {
        return Err(invalid());
    }
    Ok(())
}

fn publish(root: &Path, expected: Bundle<'_>, fault: Fault) -> io::Result<()> {
    let _guard = lock(root)?;
    let final_dir = root.join("published");
    if final_dir.try_exists()? {
        verify(&final_dir, expected)?;
        // Reconcile a potentially surviving, unacknowledged rename.
        return sync_dir(root);
    }
    let stage = tempfile::Builder::new().prefix("stage-").tempdir_in(root)?;
    for (name, bytes) in NAMES.iter().zip(expected) {
        write_sync(&stage.path().join(name), bytes)?;
    }
    write_sync(&stage.path().join("manifest"), manifest(expected).as_bytes())?;
    verify(stage.path(), expected)?;
    sync_dir(stage.path())?;
    if fault == Fault::BeforeRename {
        return Err(interrupted());
    }
    // Same-root directory rename; the lock serializes cooperating publishers
    // and readers. Existing destinations are handled above, not overwritten.
    fs::rename(stage.path(), &final_dir)?;
    if fault == Fault::AfterRename {
        return Err(interrupted());
    }
    sync_dir(root)
}

fn read_bundle(root: &Path, expected: Bundle<'_>) -> io::Result<Option<[Vec<u8>; 2]>> {
    let _guard = lock(root)?;
    let dir = root.join("published");
    if !dir.try_exists()? {
        return Ok(None);
    }
    verify(&dir, expected)?;
    // Re-admission after an interrupted rename requires a successful sync.
    sync_dir(root)?;
    Ok(Some([fs::read(dir.join(NAMES[0]))?, fs::read(dir.join(NAMES[1]))?]))
}

const ORIGINAL: Bundle<'static> = [b"binary bytes", b"debug bytes"];
const OTHER: Bundle<'static> = [b"other binary", b"debug bytes"];

#[test]
fn failure_before_rename_exposes_no_bundle() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(publish(root.path(), ORIGINAL, Fault::BeforeRename).unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert!(read_bundle(root.path(), ORIGINAL).unwrap().is_none());
    publish(root.path(), ORIGINAL, Fault::None).unwrap();
    assert!(read_bundle(root.path(), ORIGINAL).unwrap().is_some());
}

#[test]
fn interrupted_rename_is_revalidated_before_read() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(publish(root.path(), ORIGINAL, Fault::AfterRename).unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert_eq!(read_bundle(root.path(), ORIGINAL).unwrap().unwrap(), ORIGINAL.map(|b| b.to_vec()));
}

#[test]
fn identical_republish_and_conflicting_result() {
    let root = tempfile::tempdir().unwrap();
    publish(root.path(), ORIGINAL, Fault::None).unwrap();
    publish(root.path(), ORIGINAL, Fault::None).unwrap();
    assert_eq!(publish(root.path(), OTHER, Fault::None).unwrap_err().kind(), io::ErrorKind::InvalidData);
    assert_eq!(read_bundle(root.path(), ORIGINAL).unwrap().unwrap(), ORIGINAL.map(|b| b.to_vec()));
}

#[test]
fn reader_rejects_incomplete_or_changed_outputs() {
    let root = tempfile::tempdir().unwrap();
    publish(root.path(), ORIGINAL, Fault::None).unwrap();
    fs::write(root.path().join("published/debug"), b"changed").unwrap();
    assert_eq!(read_bundle(root.path(), ORIGINAL).unwrap_err().kind(), io::ErrorKind::InvalidData);
}

#[test]
fn cooperating_concurrent_publishers_and_reader() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().to_owned();
    let barrier = Arc::new(Barrier::new(3));
    std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            barrier.wait();
            publish(&path, ORIGINAL, Fault::None).unwrap();
        });
        let second = scope.spawn(|| {
            barrier.wait();
            publish(&path, ORIGINAL, Fault::None).unwrap();
        });
        let reader = scope.spawn(|| {
            barrier.wait();
            if let Some(bundle) = read_bundle(&path, ORIGINAL).unwrap() {
                assert_eq!(bundle, ORIGINAL.map(|b| b.to_vec()));
            }
        });
        first.join().unwrap();
        second.join().unwrap();
        reader.join().unwrap();
    });
    assert_eq!(read_bundle(&path, ORIGINAL).unwrap().unwrap(), ORIGINAL.map(|b| b.to_vec()));
}
