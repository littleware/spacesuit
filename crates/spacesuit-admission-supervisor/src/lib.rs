//! Fixed, bounded messages for the existing environment supervisor. The
//! Kubernetes adapter binds these local facts to API-observed Pod/container IDs.
mod facts;
#[cfg(target_os = "linux")]
pub use facts::network_facts;
pub use facts::security_facts;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};

pub const PROTECTED_ROOT: &str = "/spacesuit";
pub const EXECUTABLE: &str = "/spacesuit/admission-supervisor";
pub const SSH_CONFIGURATION: &str = "/spacesuit/ssh/sshd_config";
pub const APP_SERVER_ROOT: &str = "/tmp/spacesuit-app-server";
pub const CODEX_EXECUTABLE: &str = "/opt/spacesuit/codex-package/bin/codex";
pub const MAX_REQUEST_BYTES: usize = 4096;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenRequest {
    pub admission_nonce_digest: String,
    pub runtime_artifact_digest: String,
    pub process_generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staged_package: Option<StagedPackage>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StagedPackage {
    pub digest: String,
    pub release: String,
    pub architecture: PackageArchitecture,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageArchitecture {
    Amd64,
    Arm64,
}

impl StagedPackage {
    pub fn validate(&self) -> io::Result<()> {
        if !valid_digest(&self.digest)
            || self.release.is_empty()
            || self.release.len() > 64
            || !self
                .release
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
        {
            return Err(invalid());
        }
        Ok(())
    }
}

impl OpenRequest {
    pub fn validate(&self) -> io::Result<()> {
        if self.process_generation > 0
            && valid_digest(&self.admission_nonce_digest)
            && valid_digest(&self.runtime_artifact_digest)
            && self.staged_package.as_ref().is_none_or(|package| {
                package.validate().is_ok() && package.digest == self.runtime_artifact_digest
            })
        {
            Ok(())
        } else {
            Err(invalid())
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CloseRequest {
    pub admission_nonce_digest: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeStartRequest {
    pub admission_nonce_digest: String,
    pub process_generation: u64,
    pub runtime_artifact_digest: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeStopRequest {
    pub admission_nonce_digest: String,
    pub process_generation: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Request {
    Inspect {},
    Open(OpenRequest),
    Close(CloseRequest),
    StartRuntime(RuntimeStartRequest),
    StopRuntime(RuntimeStopRequest),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AdmissionState {
    Closed,
    Open,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProcessObservation {
    pub pid: u32,
    pub start_time_ticks: u64,
    pub runtime_artifact_digest: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Inspection {
    pub admission_nonce_digest: String,
    pub supervisor_identity_digest: String,
    pub state: AdmissionState,
    pub complete: bool,
    pub app_server_processes: Vec<ProcessObservation>,
    pub process_generation: u64,
    pub security: SecurityFacts,
}

/// Actual PID-1 kernel facts, read by the protected executable while closed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SecurityFacts {
    pub uid: u32,
    pub gid: u32,
    pub root_is_mapped: bool,
    pub no_new_privileges: bool,
    pub seccomp_mode: u32,
    pub effective_capabilities: u64,
    pub permitted_capabilities: u64,
    pub bounding_capabilities: u64,
}

/// Small metadata captured from the immutable image at build time. Reading
/// this does not execute or read the mutable environment's runtime package.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImageRuntimeFiles {
    pub image: String,
    pub runtime: String,
    pub manifest: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Response {
    Inspection(Inspection),
    Accepted {},
    Refused {},
}

pub fn valid_digest(value: &str) -> bool {
    value.len() == 71
        && value.starts_with("sha256:")
        && value[7..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut digest = String::from("sha256:");
    for byte in Sha256::digest(bytes) {
        write!(digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    digest
}

pub fn app_server_socket(nonce_digest: &str) -> io::Result<String> {
    if !valid_digest(nonce_digest) {
        return Err(invalid());
    }
    Ok(format!("{APP_SERVER_ROOT}/{}.sock", &nonce_digest[7..39]))
}

pub fn read_json<T: serde::de::DeserializeOwned>(
    mut input: impl Read,
    maximum: usize,
) -> io::Result<T> {
    let mut length = [0; 4];
    input.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > maximum {
        return Err(invalid());
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

pub fn write_json(
    mut output: impl Write,
    value: &impl Serialize,
    maximum: usize,
) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| invalid())?;
    if bytes.is_empty() || bytes.len() > maximum {
        return Err(invalid());
    }
    output.write_all(&(bytes.len() as u32).to_be_bytes())?;
    output.write_all(&bytes)?;
    output.flush()
}

pub fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid supervisor request or observation",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-CON-BACKEND-KUBERNETES-001: a fixed control call accepts no command,
    // path, PID, or extension; its nonce belongs only to the selected boot.
    #[test]
    fn closed_control_messages_and_bounds() {
        let open = OpenRequest {
            admission_nonce_digest: digest(b"boot"),
            runtime_artifact_digest: digest(b"runtime"),
            process_generation: 1,
            staged_package: None,
        };
        let mut bytes = Vec::new();
        write_json(&mut bytes, &Request::Open(open.clone()), MAX_REQUEST_BYTES).unwrap();
        let Request::Open(decoded) = read_json(bytes.as_slice(), MAX_REQUEST_BYTES).unwrap() else {
            panic!("wrong control request")
        };
        assert_eq!(decoded, open);
        decoded.validate().unwrap();
        for value in ["", "sha256:zz", "sha256:../runtime"] {
            assert!(!valid_digest(value));
            assert!(app_server_socket(value).is_err());
        }
        assert!(serde_json::from_str::<Request>(r#"{"kind":"inspect","pid":1}"#).is_err());
        assert!(
            serde_json::from_str::<OpenRequest>(&format!(
                r#"{{"admissionNonceDigest":"{}","runtimeArtifactDigest":"{}","path":"/tmp/run"}}"#,
                open.admission_nonce_digest, open.runtime_artifact_digest
            ))
            .is_err()
        );
        for length in [0, MAX_REQUEST_BYTES + 1] {
            assert!(
                read_json::<Request>(&(length as u32).to_be_bytes()[..], MAX_REQUEST_BYTES)
                    .is_err()
            );
        }
        assert!(read_json::<Request>(&bytes[..bytes.len() - 1], MAX_REQUEST_BYTES).is_err());
        assert!(write_json(Vec::new(), &open, 1).is_err());
    }
}
