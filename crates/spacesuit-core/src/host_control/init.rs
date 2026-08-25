use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use unicode_normalization::UnicodeNormalization;

use crate::configuration::{ConfigurationDocument, Digest};

use super::{ErrorCategory, HostControlError, HostControlErrorCode, Id, derived_project_id};

pub const INIT_TEMPLATE_ID: &str = "spacesuit-default";
pub const INIT_TEMPLATE_VERSION: &str = "2";
pub const INIT_TEMPLATE_OPERATION_VALUE: &str = "spacesuit-default/2";

const CONFIGURATION_TEMPLATE: &str = r#"schemaVersion: "1"
project:
  id: "{{PROJECT_ID}}"
backend:
  kind: docker
  target:
    product: docker-desktop
    context: desktop-linux
codex:
  configuration:
    approval_policy: never
    sandbox_mode: danger-full-access
{{WORKSPACE}}
environment:
  image:
    kind: image
    image:
      reference: "{{IMAGE_REFERENCE}}"
      digest: "{{IMAGE_DIGEST}}"
    platforms:
      - linux/amd64
      - linux/arm64
    verification:
      sbom: true
      provenance: true
      vulnerabilityScan: true
  runtime:
    user: developer
    init:
      - /sbin/tini
      - --
    resources:
      cpuMilli: 2000
      memoryBytes: 4294967296
      processLimit: 1024
      storageBytes: 21474836480
  tools: []
  hooks:
    hooks: []
    edges: []
  caches: []
  services: []
capabilities:
  enabled: true
  engines:
    enabled: true
    host:
      access: raw
      endpoint:
        kind: selected-backend
lifecycle:
  compute: replaceable
  workspace: durable
  codexSession: durable
  credentials: refreshable
  caches: replaceable
  copiedInputs: replaceable
  runtimeOverlay: replaceable
  controllerJournal: durable
concurrency:
  enabled: false
  maximumEnvironments: 1
  maximumSessions: 1
  maximumRuns: 1
"#;

const DEVCONTAINER_TEMPLATE: &str = r#"{
  "name": "Spacesuit: {{PROJECT_ID}}",
  "image": "spacesuit.invalid/managed-environment:attach-only",
  "initializeCommand": [
    "spacesuit",
    "start",
    "--project-root",
    "${localWorkspaceFolder}"
  ],
  "workspaceFolder": "/workspace",
  "remoteUser": "developer",
  "overrideCommand": false,
  "shutdownAction": "none"
}
"#;

const REMOTE_WORKSPACE_TEMPLATE: &str = r#"workspace:
  mode: remote
  repository:
    remote:
      kind: "{{REMOTE_KIND}}"
      url: "{{REMOTE_URL}}"
  ref:
    kind: "{{REF_KIND}}"
    value: "{{REF_VALUE}}"
  submodules: false
  lfs: false"#;

const LOCAL_WORKSPACE_TEMPLATE: &str = "workspace:\n  mode: local-only";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GitRemoteKind {
    Https,
    Ssh,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceRefKind {
    Branch,
    Tag,
    Commit,
    RemoteRef,
    PullRequest,
}

impl WorkspaceRefKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Branch => "branch",
            Self::Tag => "tag",
            Self::Commit => "commit",
            Self::RemoteRef => "remote-ref",
            Self::PullRequest => "pull-request",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceRef {
    kind: WorkspaceRefKind,
    value: String,
}

impl WorkspaceRef {
    pub fn new(kind: WorkspaceRefKind, value: impl Into<String>) -> Result<Self, HostControlError> {
        let value = value.into();
        let ordinary =
            !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control);
        let valid_commit = kind != WorkspaceRefKind::Commit
            || (value.len() == 40
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
        if !ordinary || !valid_commit {
            return Err(init_source_invalid());
        }
        Ok(Self { kind, value })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitRemote {
    kind: GitRemoteKind,
    url: String,
}

impl GitRemote {
    pub fn parse(url: impl Into<String>) -> Result<Self, HostControlError> {
        let url = url.into();
        if url.contains(['?', '#']) {
            return Err(init_source_invalid());
        }
        let kind = if let Some(rest) = url.strip_prefix("https://") {
            let Some((authority, path)) = rest.split_once('/') else {
                return Err(init_source_invalid());
            };
            if authority.is_empty() || authority.contains('@') || path.is_empty() {
                return Err(init_source_invalid());
            }
            GitRemoteKind::Https
        } else if let Some(rest) = url.strip_prefix("ssh://") {
            let Some((authority, path)) = rest.split_once('/') else {
                return Err(init_source_invalid());
            };
            let user_info = authority.split_once('@').map(|(user, _)| user);
            if authority.is_empty()
                || path.is_empty()
                || user_info.is_some_and(|user| user.contains(':'))
            {
                return Err(init_source_invalid());
            }
            GitRemoteKind::Ssh
        } else if valid_scp_style_remote(&url) {
            GitRemoteKind::Ssh
        } else {
            return Err(init_source_invalid());
        };
        if url.chars().any(char::is_whitespace) || url.contains('\\') {
            return Err(init_source_invalid());
        }
        Ok(Self { kind, url })
    }
}

fn valid_scp_style_remote(value: &str) -> bool {
    let Some((user, host_and_path)) = value.split_once('@') else {
        return false;
    };
    let Some((host, path)) = host_and_path.split_once(':') else {
        return false;
    };
    !user.is_empty()
        && user
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        && !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        && !path.is_empty()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InitSource {
    LocalOnly,
    Remote {
        remote: GitRemote,
        reference: WorkspaceRef,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedImage {
    reference: String,
    digest: Digest,
}

impl VerifiedImage {
    pub fn new(
        reference: impl Into<String>,
        digest: impl Into<String>,
        compatibility_manifest_verified: bool,
    ) -> Result<Self, HostControlError> {
        let reference = reference.into();
        if !compatibility_manifest_verified
            || reference.is_empty()
            || reference.chars().any(char::is_whitespace)
        {
            return Err(init_image_unverified());
        }
        let digest = Digest::try_from(digest.into()).map_err(|_| init_image_unverified())?;
        Ok(Self { reference, digest })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InitInput {
    pub project_root: PathBuf,
    pub source: InitSource,
    pub image: VerifiedImage,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InitializationFileManifest {
    pub path: String,
    pub content_encoding: String,
    pub content: String,
    pub byte_length: u64,
    pub content_digest: Digest,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InitializationManifest {
    pub template_id: String,
    pub template_version: String,
    pub files: [InitializationFileManifest; 2],
    pub manifest_digest: Digest,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum InitializationResultKind {
    #[serde(rename = "initialization")]
    Initialization,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InitializationOperationResult {
    pub kind: InitializationResultKind,
    pub project_id: Id,
    pub applied: bool,
    pub manifest: InitializationManifest,
}

#[derive(Clone, Eq, PartialEq)]
pub struct InitializationPreview {
    pub result: InitializationOperationResult,
    input_fingerprint: Digest,
}

pub fn preview(input: &InitInput) -> Result<InitializationPreview, HostControlError> {
    let project_root_identity = canonical_project_identity(&input.project_root)?;
    let (project_id, workspace) = match &input.source {
        InitSource::LocalOnly => (
            derived_project_id("local", &project_root_identity),
            LOCAL_WORKSPACE_TEMPLATE.to_owned(),
        ),
        InitSource::Remote { remote, reference } => {
            let mut workspace = REMOTE_WORKSPACE_TEMPLATE.to_owned();
            replace_once(
                &mut workspace,
                "{{REMOTE_KIND}}",
                match remote.kind {
                    GitRemoteKind::Https => "https",
                    GitRemoteKind::Ssh => "ssh",
                },
            )?;
            replace_once(
                &mut workspace,
                "{{REMOTE_URL}}",
                &escape_yaml_string(&remote.url)?,
            )?;
            replace_once(&mut workspace, "{{REF_KIND}}", reference.kind.as_str())?;
            replace_once(
                &mut workspace,
                "{{REF_VALUE}}",
                &escape_yaml_string(&reference.value)?,
            )?;
            (derived_project_id("git", &remote.url), workspace)
        }
    };

    let mut configuration = CONFIGURATION_TEMPLATE.to_owned();
    replace_once(&mut configuration, "{{PROJECT_ID}}", project_id.as_str())?;
    replace_once(&mut configuration, "{{WORKSPACE}}", &workspace)?;
    replace_once(
        &mut configuration,
        "{{IMAGE_REFERENCE}}",
        &escape_yaml_string(&input.image.reference)?,
    )?;
    replace_once(
        &mut configuration,
        "{{IMAGE_DIGEST}}",
        input.image.digest.as_str(),
    )?;
    validate_rendered_text(&configuration)?;
    let document = ConfigurationDocument::from_yaml_bytes(configuration.as_bytes())
        .map_err(|_| init_template_mismatch())?;
    if document.project_id() != project_id.as_str() {
        return Err(init_template_mismatch());
    }

    let mut devcontainer = DEVCONTAINER_TEMPLATE.to_owned();
    replace_once(&mut devcontainer, "{{PROJECT_ID}}", project_id.as_str())?;
    validate_rendered_text(&devcontainer)?;
    serde_json::from_str::<serde_json::Value>(&devcontainer)
        .map_err(|_| init_template_mismatch())?;

    let files = [
        file_manifest("spacesuit.yaml", configuration)?,
        file_manifest(".devcontainer/devcontainer.json", devcontainer)?,
    ];
    let manifest_digest = manifest_digest(&files)?;
    Ok(InitializationPreview {
        input_fingerprint: input_fingerprint(input, &project_root_identity)?,
        result: InitializationOperationResult {
            kind: InitializationResultKind::Initialization,
            project_id,
            applied: false,
            manifest: InitializationManifest {
                template_id: INIT_TEMPLATE_ID.to_owned(),
                template_version: INIT_TEMPLATE_VERSION.to_owned(),
                files,
                manifest_digest,
            },
        },
    })
}

pub fn apply(
    input: &InitInput,
    preview: InitializationPreview,
) -> Result<InitializationOperationResult, HostControlError> {
    let current = self::preview(input)?;
    if current != preview {
        return Err(init_template_mismatch());
    }
    let mut result = preview.result;
    validate_preview(&result)?;
    let root = fs::canonicalize(&input.project_root)
        .map_err(|error| HostControlError::io("project root resolution", &error))?;
    let metadata = fs::metadata(&root)
        .map_err(|error| HostControlError::io("project root inspection", &error))?;
    if !metadata.is_dir() {
        return Err(init_source_invalid());
    }

    let devcontainer_directory = root.join(".devcontainer");
    require_absent(&root.join("spacesuit.yaml"))?;
    require_absent(&devcontainer_directory)?;

    let suffix = &result.manifest.manifest_digest.as_str()[7..23];
    let mut staged = StagedPaths::default();
    for (index, file) in result.manifest.files.iter().enumerate() {
        let stage = root.join(format!(".spacesuit-init-{suffix}-{index}.tmp"));
        let stage_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stage)
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    init_conflict()
                } else {
                    HostControlError::io("initialization staging", &error)
                }
            })?;
        staged.0.push(stage);
        write_and_sync(stage_file, file.content.as_bytes())?;
    }

    fs::create_dir(&devcontainer_directory).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            init_conflict()
        } else {
            HostControlError::io("initialization directory creation", &error)
        }
    })?;
    let mut published = PublishedPaths::new(devcontainer_directory.clone());
    for (file, stage) in result.manifest.files.iter().zip(&staged.0) {
        let destination = root.join(&file.path);
        fs::hard_link(stage, &destination).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                init_conflict()
            } else {
                HostControlError::io("initialization publish", &error)
            }
        })?;
        published.files.push(destination);
    }
    for stage in &staged.0 {
        fs::remove_file(stage)
            .map_err(|error| HostControlError::io("initialization staging cleanup", &error))?;
    }
    staged.0.clear();
    sync_directory(&devcontainer_directory);
    sync_directory(&root);
    published.commit();
    result.applied = true;
    Ok(result)
}

fn validate_preview(preview: &InitializationOperationResult) -> Result<(), HostControlError> {
    let [configuration, devcontainer] = &preview.manifest.files;
    let mut expected_devcontainer = DEVCONTAINER_TEMPLATE.to_owned();
    replace_once(
        &mut expected_devcontainer,
        "{{PROJECT_ID}}",
        preview.project_id.as_str(),
    )?;
    let valid = preview.kind == InitializationResultKind::Initialization
        && !preview.applied
        && preview.manifest.template_id == INIT_TEMPLATE_ID
        && preview.manifest.template_version == INIT_TEMPLATE_VERSION
        && configuration.path == "spacesuit.yaml"
        && devcontainer.path == ".devcontainer/devcontainer.json"
        && preview.manifest.files.iter().all(|file| {
            file.content_encoding == "utf-8"
                && validate_rendered_text(&file.content).is_ok()
                && u64::try_from(file.content.len()).is_ok_and(|length| length == file.byte_length)
                && Digest::of_bytes(file.content.as_bytes()) == file.content_digest
        })
        && ConfigurationDocument::from_yaml_bytes(configuration.content.as_bytes())
            .is_ok_and(|document| document.project_id() == preview.project_id.as_str())
        && serde_json::from_str::<serde_json::Value>(&devcontainer.content).is_ok()
        && devcontainer.content == expected_devcontainer
        && manifest_digest(&preview.manifest.files)? == preview.manifest.manifest_digest;
    if valid {
        Ok(())
    } else {
        Err(init_template_mismatch())
    }
}

fn validate_rendered_text(content: &str) -> Result<(), HostControlError> {
    if content.contains("{{")
        || content.contains("}}")
        || content.contains('\r')
        || content.starts_with('\u{feff}')
        || !content.ends_with('\n')
    {
        Err(init_template_mismatch())
    } else {
        Ok(())
    }
}

fn file_manifest(
    path: &str,
    content: String,
) -> Result<InitializationFileManifest, HostControlError> {
    let byte_length = u64::try_from(content.len()).map_err(|_| init_template_mismatch())?;
    let content_digest = Digest::of_bytes(content.as_bytes());
    Ok(InitializationFileManifest {
        path: path.to_owned(),
        content_encoding: "utf-8".to_owned(),
        content,
        byte_length,
        content_digest,
    })
}

fn manifest_digest(files: &[InitializationFileManifest; 2]) -> Result<Digest, HostControlError> {
    let projections = files
        .iter()
        .map(|file| {
            json!({
                "path": file.path,
                "contentEncoding": file.content_encoding,
                "byteLength": file.byte_length,
                "contentDigest": file.content_digest,
            })
        })
        .collect::<Vec<_>>();
    Digest::of_json(&serde_json::Value::Array(projections)).map_err(|_| init_template_mismatch())
}

fn input_fingerprint(
    input: &InitInput,
    project_root_identity: &str,
) -> Result<Digest, HostControlError> {
    let source = match &input.source {
        InitSource::LocalOnly => json!({"mode": "local-only"}),
        InitSource::Remote { remote, reference } => json!({
            "mode": "remote",
            "remoteKind": match remote.kind {
                GitRemoteKind::Https => "https",
                GitRemoteKind::Ssh => "ssh",
            },
            "remoteUrl": remote.url.as_str(),
            "refKind": reference.kind.as_str(),
            "refValue": reference.value.as_str(),
        }),
    };
    Digest::of_json(&json!({
        "template": INIT_TEMPLATE_OPERATION_VALUE,
        "projectRootIdentity": project_root_identity,
        "source": source,
        "imageReference": input.image.reference.as_str(),
        "imageDigest": &input.image.digest,
    }))
    .map_err(|_| init_template_mismatch())
}

fn canonical_project_identity(path: &Path) -> Result<String, HostControlError> {
    let path = fs::canonicalize(path)
        .map_err(|error| HostControlError::io("project root resolution", &error))?;
    if !path.is_dir() {
        return Err(init_source_invalid());
    }
    let identity = path
        .to_str()
        .ok_or_else(init_source_invalid)?
        .nfc()
        .collect::<String>();
    #[cfg(windows)]
    let identity = identity
        .strip_prefix(r"\\?\")
        .unwrap_or(&identity)
        .replace('\\', "/")
        .to_lowercase();
    Ok(identity)
}

fn replace_once(content: &mut String, token: &str, value: &str) -> Result<(), HostControlError> {
    if content.matches(token).count() != 1 {
        return Err(init_template_mismatch());
    }
    *content = content.replacen(token, value, 1);
    Ok(())
}

fn escape_yaml_string(value: &str) -> Result<String, HostControlError> {
    let quoted = serde_json::to_string(value).map_err(|_| init_source_invalid())?;
    let escaped = quoted
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .ok_or_else(init_source_invalid)?;
    let round_trip: String =
        serde_json::from_str(&format!("\"{escaped}\"")).map_err(|_| init_source_invalid())?;
    if round_trip == value {
        Ok(escaped.to_owned())
    } else {
        Err(init_source_invalid())
    }
}

fn write_and_sync(mut file: fs::File, bytes: &[u8]) -> Result<(), HostControlError> {
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| HostControlError::io("initialization write", &error))
}

#[cfg(unix)]
fn sync_directory(path: &Path) {
    if let Ok(directory) = fs::File::open(path) {
        let _ = directory.sync_all();
    }
}

#[cfg(windows)]
fn sync_directory(_path: &Path) {}

fn require_absent(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(init_conflict()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(HostControlError::io(
            "initialization destination inspection",
            &error,
        )),
    }
}

#[derive(Default)]
struct StagedPaths(Vec<PathBuf>);

impl Drop for StagedPaths {
    fn drop(&mut self) {
        for path in self.0.iter().rev() {
            let _ = fs::remove_file(path);
        }
    }
}

struct PublishedPaths {
    files: Vec<PathBuf>,
    directory: PathBuf,
    committed: bool,
}

impl PublishedPaths {
    fn new(directory: PathBuf) -> Self {
        Self {
            files: Vec::new(),
            directory,
            committed: false,
        }
    }

    fn commit(&mut self) {
        self.committed = true;
    }
}

impl Drop for PublishedPaths {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for path in self.files.iter().rev() {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.directory);
    }
}

fn init_source_invalid() -> HostControlError {
    HostControlError::new(
        HostControlErrorCode::InitSourceInvalid,
        ErrorCategory::Prerequisite,
        "initialization source is missing, ambiguous, or invalid",
        false,
    )
}

fn init_image_unverified() -> HostControlError {
    HostControlError::new(
        HostControlErrorCode::InitImageUnverified,
        ErrorCategory::Prerequisite,
        "installed environment image identity is absent or unverified",
        false,
    )
}

fn init_template_mismatch() -> HostControlError {
    HostControlError::new(
        HostControlErrorCode::InitTemplateMismatch,
        ErrorCategory::Internal,
        "initialization template, rendered bytes, or manifest do not match the frozen contract",
        false,
    )
}

fn init_conflict() -> HostControlError {
    HostControlError::new(
        HostControlErrorCode::Conflict,
        ErrorCategory::Prerequisite,
        "initialization destination or staging path already exists",
        false,
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::{
        configuration::ConfigurationDocument,
        host_control::{HostControlErrorCode, test_support::TestDirectory},
    };

    use super::{
        CONFIGURATION_TEMPLATE, DEVCONTAINER_TEMPLATE, GitRemote, InitInput, InitSource,
        LOCAL_WORKSPACE_TEMPLATE, REMOTE_WORKSPACE_TEMPLATE, VerifiedImage, WorkspaceRef,
        WorkspaceRefKind, apply, preview,
    };

    fn image() -> VerifiedImage {
        VerifiedImage::new(
            "ghcr.io/example/spacesuit",
            "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            true,
        )
        .unwrap()
    }

    #[test]
    fn embedded_templates_match_the_canonical_contract_when_present() {
        let contract = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../spec/system/interfaces/host-control/init-template-v2.yaml");
        if !contract.is_file() {
            return;
        }
        let source = fs::read_to_string(contract).unwrap();
        let document: serde_yaml_ng::Value = serde_yaml_ng::from_str(&source).unwrap();
        assert_eq!(
            document["manifest"]["files"][0]["contentTemplate"].as_str(),
            Some(CONFIGURATION_TEMPLATE)
        );
        assert_eq!(
            document["manifest"]["files"][1]["contentTemplate"].as_str(),
            Some(DEVCONTAINER_TEMPLATE)
        );
        assert_eq!(
            document["workspaceVariants"]["remote"]["content"].as_str(),
            Some(REMOTE_WORKSPACE_TEMPLATE)
        );
        assert_eq!(
            document["workspaceVariants"]["localOnly"]["content"].as_str(),
            Some(LOCAL_WORKSPACE_TEMPLATE)
        );
    }

    #[test]
    fn local_preview_is_two_deterministic_schema_valid_files() {
        let directory = TestDirectory::new();
        let input = InitInput {
            project_root: directory.path().to_owned(),
            source: InitSource::LocalOnly,
            image: image(),
        };
        let left = preview(&input).unwrap();
        let right = preview(&input).unwrap();
        assert!(left == right);
        assert!(!left.result.applied);
        assert_eq!(left.result.manifest.files.len(), 2);
        assert_eq!(left.result.manifest.files[0].path, "spacesuit.yaml");
        assert_eq!(
            left.result.manifest.files[1].path,
            ".devcontainer/devcontainer.json"
        );
        assert!(left.result.manifest.files[0].content.ends_with('\n'));
        assert!(!left.result.manifest.files[0].content.contains('\r'));
        let document = ConfigurationDocument::from_yaml_bytes(
            left.result.manifest.files[0].content.as_bytes(),
        )
        .unwrap();
        let codex = document.codex_configuration().unwrap();
        assert_eq!(codex["approval_policy"], "never");
        assert_eq!(codex["sandbox_mode"], "danger-full-access");
        serde_json::from_str::<serde_json::Value>(&left.result.manifest.files[1].content).unwrap();

        let value = serde_json::to_value(&left.result).unwrap();
        assert_eq!(value["kind"], "initialization");
        assert!(value.get("environmentId").is_none());
        assert_eq!(value["manifest"]["files"].as_array().unwrap().len(), 2);
        let decoded: super::InitializationOperationResult = serde_json::from_value(value).unwrap();
        assert!(decoded == left.result);
    }

    #[test]
    fn remote_values_are_escaped_and_the_exact_url_drives_identity() {
        let directory = TestDirectory::new();
        let remote = GitRemote::parse("git@example.test:owner/repo.git").unwrap();
        let reference =
            WorkspaceRef::new(WorkspaceRefKind::Branch, "feature/quoted-\"name").unwrap();
        let result = preview(&InitInput {
            project_root: directory.path().to_owned(),
            source: InitSource::Remote { remote, reference },
            image: image(),
        })
        .unwrap();
        let document = ConfigurationDocument::from_yaml_bytes(
            result.result.manifest.files[0].content.as_bytes(),
        )
        .unwrap();
        assert_eq!(document.project_id(), result.result.project_id.as_str());
        assert!(
            result.result.manifest.files[0]
                .content
                .contains("quoted-\\\"name")
        );
    }

    #[test]
    fn apply_publishes_exact_bytes_once_and_never_overwrites() {
        let directory = TestDirectory::new();
        let input = InitInput {
            project_root: directory.path().to_owned(),
            source: InitSource::LocalOnly,
            image: image(),
        };
        let expected = preview(&input).unwrap();
        let expected_configuration = expected.result.manifest.files[0].content.clone();
        let expected_devcontainer = expected.result.manifest.files[1].content.clone();
        let result = apply(&input, expected).unwrap();
        assert!(result.applied);
        assert_eq!(
            fs::read_to_string(directory.path().join("spacesuit.yaml")).unwrap(),
            expected_configuration
        );
        assert_eq!(
            fs::read_to_string(
                directory
                    .path()
                    .join(".devcontainer")
                    .join("devcontainer.json")
            )
            .unwrap(),
            expected_devcontainer
        );

        let error = match apply(&input, preview(&input).unwrap()) {
            Ok(_) => panic!("existing configuration was overwritten"),
            Err(error) => error,
        };
        assert_eq!(error.code, HostControlErrorCode::Conflict);
        assert_eq!(
            fs::read_to_string(directory.path().join("spacesuit.yaml")).unwrap(),
            expected_configuration
        );
    }

    #[test]
    fn existing_devcontainer_conflicts_before_any_write() {
        let directory = TestDirectory::new();
        fs::create_dir(directory.path().join(".devcontainer")).unwrap();
        let input = InitInput {
            project_root: directory.path().to_owned(),
            source: InitSource::LocalOnly,
            image: image(),
        };

        let error = match apply(&input, preview(&input).unwrap()) {
            Ok(_) => panic!("existing Dev Containers path was accepted"),
            Err(error) => error,
        };

        assert_eq!(error.code, HostControlErrorCode::Conflict);
        assert!(!directory.path().join("spacesuit.yaml").exists());
        assert_eq!(
            fs::read_dir(directory.path().join(".devcontainer"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn preview_cannot_be_applied_to_a_changed_project_root() {
        let first = TestDirectory::new();
        let second = TestDirectory::new();
        let remote = GitRemote::parse("git@example.test:owner/repo.git").unwrap();
        let reference = WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap();
        let first_input = InitInput {
            project_root: first.path().to_owned(),
            source: InitSource::Remote {
                remote: remote.clone(),
                reference: reference.clone(),
            },
            image: image(),
        };
        let second_input = InitInput {
            project_root: second.path().to_owned(),
            source: InitSource::Remote { remote, reference },
            image: image(),
        };
        let candidate = preview(&first_input).unwrap();
        assert!(apply(&second_input, candidate).is_err());
        assert_eq!(fs::read_dir(second.path()).unwrap().count(), 0);
    }

    #[test]
    fn invalid_or_unverified_sources_fail_before_any_write() {
        let directory = TestDirectory::new();
        assert!(GitRemote::parse("https://token@example.test/repo.git").is_err());
        assert!(
            VerifiedImage::new(
                "ghcr.io/example/image",
                "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                false,
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
