//! Fixed, bounded messages for the existing environment supervisor. The
//! Kubernetes adapter binds these local facts to API-observed Pod/container IDs.
mod facts;
#[cfg(unix)]
pub mod package;
#[cfg(target_os = "linux")]
pub use facts::network_facts;
pub use facts::security_facts;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::time::Duration;

pub const PROTECTED_ROOT: &str = "/spacesuit";
pub const EXECUTABLE: &str = "/spacesuit/admission-supervisor";
pub const SSH_CONFIGURATION: &str = "/spacesuit/ssh/sshd_config";
pub const APP_SERVER_ROOT: &str = "/tmp/spacesuit-app-server";
pub const CODEX_EXECUTABLE: &str = "/opt/spacesuit/codex-package/bin/codex";
pub const MAX_REQUEST_BYTES: usize = 4096;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024;
pub const ADMISSION_MAXIMUM_AGE: Duration = Duration::from_millis(2000);
pub const PROTECTED_CAPABILITY_MASK: u64 =
    (1 << 0) | (1 << 1) | (1 << 3) | (1 << 4) | (1 << 6) | (1 << 7) | (1 << 18) | (1 << 31);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareOpenRequest {
    pub admission_nonce_digest: String,
    pub runtime_artifact_digest: String,
    pub process_generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staged_package: Option<StagedPackage>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedOpen {
    pub admission_attempt_token: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenRequest {
    pub admission_nonce_digest: String,
    pub runtime_artifact_digest: String,
    pub process_generation: u64,
    pub admission_attempt_token: String,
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

impl PrepareOpenRequest {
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

impl OpenRequest {
    pub fn validate(&self) -> io::Result<()> {
        if self.process_generation > 0
            && valid_digest(&self.admission_nonce_digest)
            && valid_digest(&self.runtime_artifact_digest)
            && valid_digest(&self.admission_attempt_token)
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
    PrepareOpen(PrepareOpenRequest),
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

impl Inspection {
    /// Validate the protected primary's existing kernel and identity contract.
    /// Admission and process state are checked by the operation using these facts.
    pub fn validate_protected_primary(&self) -> io::Result<()> {
        let security = &self.security;
        if !valid_digest(&self.admission_nonce_digest)
            || !valid_digest(&self.supervisor_identity_digest)
            || !security.root_is_mapped
            || security.uid != 1000
            || security.gid != 1000
            || security.seccomp_mode != 2
            || [
                security.effective_capabilities,
                security.permitted_capabilities,
                security.bounding_capabilities,
            ]
            .into_iter()
            .any(|bits| bits & !PROTECTED_CAPABILITY_MASK != 0)
        {
            return Err(invalid());
        }
        Ok(())
    }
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
    PreparedOpen(PreparedOpen),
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

    #[test]
    fn protected_primary_validates_kernel_facts_without_admitting_a_boot() {
        let mut inspection = Inspection {
            admission_nonce_digest: digest(b"boot"),
            supervisor_identity_digest: digest(b"supervisor"),
            state: AdmissionState::Closed,
            complete: true,
            app_server_processes: Vec::new(),
            process_generation: 0,
            security: SecurityFacts {
                uid: 1000,
                gid: 1000,
                root_is_mapped: true,
                no_new_privileges: false,
                seccomp_mode: 2,
                effective_capabilities: 1,
                permitted_capabilities: 1 << 7,
                bounding_capabilities: 1 << 31,
            },
        };
        inspection.validate_protected_primary().unwrap();
        let invalid_facts: [fn(&mut Inspection); 9] = [
            |value| value.admission_nonce_digest = "invalid".into(),
            |value| value.supervisor_identity_digest = "invalid".into(),
            |value| value.security.root_is_mapped = false,
            |value| value.security.uid = 0,
            |value| value.security.gid = 0,
            |value| value.security.seccomp_mode = 0,
            |value| value.security.effective_capabilities = 1 << 12,
            |value| value.security.permitted_capabilities = 1 << 12,
            |value| value.security.bounding_capabilities = 1 << 12,
        ];
        for invalidate in invalid_facts {
            let mut invalid = inspection.clone();
            invalidate(&mut invalid);
            assert!(invalid.validate_protected_primary().is_err());
        }
        inspection.security.no_new_privileges = true;
        inspection.security.effective_capabilities = 0;
        inspection.security.permitted_capabilities = 0;
        inspection.security.bounding_capabilities = 0;
        inspection.validate_protected_primary().unwrap();
    }

    // TC-CON-BACKEND-KUBERNETES-001: a fixed control call accepts no command,
    // path, PID, or extension; its nonce belongs only to the selected boot.
    #[test]
    fn closed_control_messages_and_bounds() {
        let prepare = PrepareOpenRequest {
            admission_nonce_digest: digest(b"boot"),
            runtime_artifact_digest: digest(b"runtime"),
            process_generation: 1,
            staged_package: None,
        };
        let mut bytes = Vec::new();
        write_json(
            &mut bytes,
            &Request::PrepareOpen(prepare.clone()),
            MAX_REQUEST_BYTES,
        )
        .unwrap();
        let Request::PrepareOpen(decoded) = read_json(bytes.as_slice(), MAX_REQUEST_BYTES).unwrap()
        else {
            panic!("wrong preparation request")
        };
        assert_eq!(decoded, prepare);
        decoded.validate().unwrap();
        let prepared = PreparedOpen {
            admission_attempt_token: digest(b"attempt"),
        };
        bytes.clear();
        write_json(
            &mut bytes,
            &Response::PreparedOpen(prepared.clone()),
            MAX_RESPONSE_BYTES,
        )
        .unwrap();
        let Response::PreparedOpen(decoded) =
            read_json(bytes.as_slice(), MAX_RESPONSE_BYTES).unwrap()
        else {
            panic!("wrong preparation response")
        };
        assert_eq!(decoded, prepared);
        let open = OpenRequest {
            admission_nonce_digest: prepare.admission_nonce_digest.clone(),
            runtime_artifact_digest: prepare.runtime_artifact_digest.clone(),
            process_generation: prepare.process_generation,
            admission_attempt_token: prepared.admission_attempt_token,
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
        let mut missing = serde_json::to_value(&open).unwrap();
        missing
            .as_object_mut()
            .unwrap()
            .remove("admissionAttemptToken");
        assert!(serde_json::from_value::<OpenRequest>(missing).is_err());
        for (field, value) in [
            ("path", serde_json::json!("/tmp/run")),
            ("deadline", serde_json::json!(100)),
            ("stagedPackage", serde_json::json!(null)),
        ] {
            let mut request = serde_json::to_value(&open).unwrap();
            request[field] = value;
            assert!(serde_json::from_value::<OpenRequest>(request).is_err());
        }
        let mut malformed = open.clone();
        malformed.admission_attempt_token = "sha256:invalid".to_owned();
        assert!(malformed.validate().is_err());
        malformed = open.clone();
        malformed.process_generation = 0;
        assert!(malformed.validate().is_err());
        let mut staged = prepare;
        let mut unknown = serde_json::to_value(&staged).unwrap();
        unknown["command"] = serde_json::json!("run");
        assert!(serde_json::from_value::<PrepareOpenRequest>(unknown).is_err());
        staged.process_generation = 0;
        assert!(staged.validate().is_err());
        staged.process_generation = 1;
        staged.staged_package = Some(StagedPackage {
            digest: staged.runtime_artifact_digest.clone(),
            release: "1.2.3+candidate".to_owned(),
            architecture: PackageArchitecture::Amd64,
        });
        staged.validate().unwrap();
        staged.staged_package.as_mut().unwrap().digest = digest(b"different runtime");
        assert!(staged.validate().is_err());
        staged.staged_package.as_mut().unwrap().digest = staged.runtime_artifact_digest.clone();
        staged.staged_package.as_mut().unwrap().release = "../runtime".to_owned();
        assert!(staged.validate().is_err());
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
