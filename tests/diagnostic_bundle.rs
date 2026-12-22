//! TC-ACC-HOST-CONTROL-001: exercise the actual CLI in separate processes.

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

#[cfg(any(target_os = "macos", windows))]
use serde_json::Value;

struct Fixture {
    root: PathBuf,
    state: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let mut nonce = [0_u8; 16];
        getrandom::getrandom(&mut nonce).unwrap();
        let id = u128::from_ne_bytes(nonce);
        let root = std::env::temp_dir().join(format!("spacesuit-diagnostic-{id:032x}"));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("home")).unwrap();
        let state = if cfg!(windows) {
            // Windows known folders do not honor HOME/XDG_DATA_HOME overrides.
            dirs::data_local_dir().unwrap().join("spacesuit")
        } else if cfg!(target_os = "macos") {
            root.join("home/Library/Application Support/spacesuit")
        } else {
            root.join("data/spacesuit")
        };
        for name in [
            "diagnostic-preview.json",
            "diagnostic-preview.json.new",
            "diagnostic-preview.json.previous",
        ] {
            assert!(
                !state.join(name).exists(),
                "preserve an existing diagnostic preview"
            );
        }
        Self { root, state }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_spacesuit"))
            .current_dir(&self.root)
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .args(args)
            .output()
            .unwrap()
    }
}

#[cfg(any(target_os = "macos", windows))]
impl Fixture {
    fn json(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn refused(&self, args: &[&str]) {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("OPS_DESTRUCTIVE_REFUSED"));
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
#[test]
fn unsupported_host_refuses_bundle_preview_without_writing_records() {
    let fixture = Fixture::new();
    let output = fixture.run(&["doctor", "bundle-preview", "bundle.tar.gz"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("OPS_INVALID_REQUEST"));
    assert!(error.contains("not a supported native Spacesuit host"));
    assert!(!fixture.state.join("diagnostic-preview.json").exists());
    assert!(!fixture.root.join("bundle.tar.gz").exists());
}

#[cfg(any(target_os = "macos", windows))]
#[test]
#[cfg_attr(
    windows,
    ignore = "uses native per-user operations store; requires an unused diagnostic preview slot"
)]
fn separate_commands_archive_exact_previewed_records_after_observation_changes() {
    use std::{collections::BTreeMap, io::Read};

    use flate2::read::GzDecoder;
    use spacesuit_core::configuration::Digest;

    let fixture = Fixture::new();
    let preview = fixture.json(&["doctor", "bundle-preview", "bundle.tar.gz"]);
    assert!(!fixture.root.join("bundle.tar.gz").exists());
    let later = fixture.json(&["doctor", "inspect", "--format", "json"]);
    let result = fixture.json(&[
        "doctor",
        "bundle-create",
        "bundle.tar.gz",
        "--consent",
        preview["consentId"].as_str().unwrap(),
    ]);
    assert_eq!(result["manifestDigest"], preview["manifestDigest"]);
    assert!(!fixture.state.join("diagnostic-preview.json").exists());
    let archive_bytes = fs::read(fixture.root.join("bundle.tar.gz")).unwrap();
    assert_eq!(
        result["bundleDigest"],
        Digest::of_bytes(&archive_bytes).as_str()
    );
    let mut archive = tar::Archive::new(GzDecoder::new(archive_bytes.as_slice()));
    let mut records = BTreeMap::new();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let name = entry.path().unwrap().to_string_lossy().into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert!(records.insert(name, bytes).is_none());
    }
    let manifest: Value =
        serde_json::from_slice(&records.remove("manifest.json").unwrap()).unwrap();
    assert_eq!(manifest, preview);
    let entries = preview["entries"].as_array().unwrap();
    assert_eq!(records.len(), entries.len());
    for entry in entries {
        let bytes = &records[&format!("records/{}.json", entry["recordId"].as_str().unwrap())];
        assert_eq!(bytes.len() as u64, entry["byteLength"].as_u64().unwrap());
        assert_eq!(entry["contentDigest"], Digest::of_bytes(bytes).as_str());
    }
    let doctor: Value = serde_json::from_slice(&records["records/doctor.json"]).unwrap();
    assert_ne!(doctor["evaluatedAt"], later["evaluatedAt"]);
}

#[cfg(any(target_os = "macos", windows))]
#[test]
#[cfg_attr(
    windows,
    ignore = "uses native per-user operations store; requires an unused diagnostic preview slot"
)]
fn replacement_and_changed_inputs_require_matching_consent_without_overwrite() {
    let fixture = Fixture::new();
    let old = fixture.json(&["doctor", "bundle-preview", "old.tar.gz"]);
    let preview = fixture.json(&["doctor", "bundle-preview", "bundle.tar.gz"]);
    let consent = preview["consentId"].as_str().unwrap();
    fixture.refused(&[
        "doctor",
        "bundle-create",
        "old.tar.gz",
        "--consent",
        old["consentId"].as_str().unwrap(),
    ]);
    fixture.refused(&[
        "doctor",
        "bundle-create",
        "other.tar.gz",
        "--consent",
        consent,
    ]);
    fixture.refused(&[
        "doctor",
        "bundle-create",
        "bundle.tar.gz",
        "--consent",
        consent,
        "--environment",
        "another-environment",
    ]);
    fixture.refused(&[
        "doctor",
        "bundle-create",
        "bundle.tar.gz",
        "--consent",
        "diagnostic-consent:wrong",
    ]);
    let path = fixture.state.join("diagnostic-preview.json");
    let valid = fs::read(&path).unwrap();
    let mut pending: Value = serde_json::from_slice(&valid).unwrap();
    let doctor = pending["records"]["doctor"]["bytes"]
        .as_str()
        .unwrap()
        .to_owned();
    pending["records"]["doctor"]["bytes"] = format!("{doctor} ").into();
    fs::write(&path, serde_json::to_vec(&pending).unwrap()).unwrap();
    fixture.refused(&[
        "doctor",
        "bundle-create",
        "bundle.tar.gz",
        "--consent",
        consent,
    ]);
    for name in ["old.tar.gz", "other.tar.gz", "bundle.tar.gz"] {
        assert!(!fixture.root.join(name).exists());
    }
    fs::write(&path, valid).unwrap();
    let destination = fixture.root.join("bundle.tar.gz");
    fs::write(&destination, b"existing owner data").unwrap();
    assert!(
        !fixture
            .run(&[
                "doctor",
                "bundle-create",
                "bundle.tar.gz",
                "--consent",
                consent
            ])
            .status
            .success()
    );
    assert_eq!(fs::read(&destination).unwrap(), b"existing owner data");
    assert!(path.exists());
    fs::remove_file(&destination).unwrap();
    fixture.json(&[
        "doctor",
        "bundle-create",
        "bundle.tar.gz",
        "--consent",
        consent,
    ]);
    assert!(!path.exists());
}
