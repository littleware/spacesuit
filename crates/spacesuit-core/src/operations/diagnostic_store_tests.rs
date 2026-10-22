//! TC-ACC-HOST-CONTROL-001: persisted preview integrity and bounded recovery.

use std::{fs, fs::File};

use super::{MAX_DIAGNOSTIC_BYTES, OperationsStore, read_bounded_file_limit};
use crate::{
    configuration::Digest,
    host_control::test_support::TestDirectory,
    operations::{DiagnosticDestination, DiagnosticSnapshot, VersionReport},
};

fn snapshot() -> DiagnosticSnapshot {
    let mut snapshot = DiagnosticSnapshot::new();
    snapshot
        .add_version(&VersionReport::current().unwrap())
        .unwrap();
    snapshot
}

#[test]
fn interrupted_preview_replacement_recovers_under_the_same_exclusive_lock() {
    let directory = TestDirectory::new();
    let store = OperationsStore::open(directory.path().join("state")).unwrap();
    let destination = DiagnosticDestination::new(directory.path().join("bundle.tar.gz")).unwrap();
    let selection = Digest::of_bytes(b"selection");
    let preview = store
        .preview_diagnostics(snapshot(), &destination, &selection)
        .unwrap();
    let (lock, path) = store.lock_diagnostic_snapshot().unwrap();
    assert!(
        store
            .preview_diagnostics(snapshot(), &destination, &selection)
            .is_err()
    );
    assert!(
        store
            .create_diagnostic_bundle(&destination, &selection, &preview.consent_id)
            .is_err()
    );
    fs::rename(&path, path.with_extension("json.previous")).unwrap();
    fs::write(path.with_extension("json.new"), b"interrupted write").unwrap();
    drop(lock);
    store
        .create_diagnostic_bundle(&destination, &selection, &preview.consent_id)
        .unwrap();
    for candidate in [
        &path,
        &path.with_extension("json.previous"),
        &path.with_extension("json.new"),
    ] {
        assert!(!candidate.exists());
    }
    assert!(directory.path().join("bundle.tar.gz").is_file());
}

#[test]
fn pending_scope_rewrite_cannot_rebind_existing_consent() {
    let directory = TestDirectory::new();
    let root = directory.path().join("state");
    let store = OperationsStore::open(&root).unwrap();
    let destination = DiagnosticDestination::new(directory.path().join("bundle.tar.gz")).unwrap();
    let selection = Digest::of_bytes(b"first selection");
    let other = Digest::of_bytes(b"second selection");
    let preview = store
        .preview_diagnostics(snapshot(), &destination, &selection)
        .unwrap();
    let path = root.join("diagnostic-preview.json");
    let mut pending: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    pending["selection"] = serde_json::to_value(&other).unwrap();
    fs::write(&path, serde_json::to_vec(&pending).unwrap()).unwrap();
    assert!(
        store
            .create_diagnostic_bundle(&destination, &other, &preview.consent_id)
            .is_err()
    );
    assert!(!directory.path().join("bundle.tar.gz").exists());
    assert!(path.exists());
}

#[test]
fn invalid_pending_state_never_publishes_an_archive() {
    let directory = TestDirectory::new();
    let root = directory.path().join("state");
    let store = OperationsStore::open(&root).unwrap();
    let destination = DiagnosticDestination::new(directory.path().join("bundle.tar.gz")).unwrap();
    let selection = Digest::of_bytes(b"selection");
    let preview = store
        .preview_diagnostics(snapshot(), &destination, &selection)
        .unwrap();
    let path = root.join("diagnostic-preview.json");
    let valid = fs::read(&path).unwrap();
    let mut unsafe_id: serde_json::Value = serde_json::from_slice(&valid).unwrap();
    let mut record = unsafe_id["records"]
        .as_object_mut()
        .unwrap()
        .remove("version")
        .unwrap();
    record["id"] = "../outside".into();
    unsafe_id["records"]["../outside"] = record;
    for bytes in [
        b"not json".to_vec(),
        serde_json::to_vec(&unsafe_id).unwrap(),
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(
            store
                .create_diagnostic_bundle(&destination, &selection, &preview.consent_id)
                .is_err()
        );
        assert!(!directory.path().join("bundle.tar.gz").exists());
    }
    File::create(&path)
        .unwrap()
        .set_len(MAX_DIAGNOSTIC_BYTES + 1)
        .unwrap();
    assert!(
        store
            .create_diagnostic_bundle(&destination, &selection, &preview.consent_id)
            .is_err()
    );
    fs::remove_file(&path).unwrap();
    assert!(
        store
            .create_diagnostic_bundle(&destination, &selection, &preview.consent_id)
            .is_err()
    );
    assert!(!directory.path().join("bundle.tar.gz").exists());
}

#[test]
fn pending_file_read_enforces_the_declared_size_boundary() {
    let directory = TestDirectory::new();
    let path = directory.path().join("pending.json");
    let file = File::create(&path).unwrap();
    for size in [
        MAX_DIAGNOSTIC_BYTES - 1,
        MAX_DIAGNOSTIC_BYTES,
        MAX_DIAGNOSTIC_BYTES + 1,
    ] {
        file.set_len(size).unwrap();
        let result = read_bounded_file_limit(&path, "diagnostic test", MAX_DIAGNOSTIC_BYTES);
        if size <= MAX_DIAGNOSTIC_BYTES {
            assert_eq!(result.unwrap().len() as u64, size);
        } else {
            assert!(result.is_err());
        }
    }
}
