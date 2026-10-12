use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{WorkspaceError, schema};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum WorkspaceContract {
    Plan(WorkspacePlan),
    Selector(WorkspaceCreationSelector),
    State(WorkspaceState),
    Receipt(WorkspaceReceipt),
    Export(WorkspaceExport),
    Recovery(WorkspaceRecovery),
}

impl WorkspaceContract {
    pub fn from_json(value: serde_json::Value) -> Result<Self, WorkspaceError> {
        schema::validate_root(&value)?;
        let contract: Self = serde_json::from_value(value).map_err(|_| {
            WorkspaceError::source(
                "/workspace",
                "workspace value could not be decoded into the frozen interface",
            )
        })?;
        contract.validate_semantics()?;
        Ok(contract)
    }

    fn validate_semantics(&self) -> Result<(), WorkspaceError> {
        match self {
            Self::Selector(WorkspaceCreationSelector::Remote {
                repository,
                requested_ref,
                ..
            }) => {
                repository.canonical_remote.validate()?;
                if let Some(reference) = requested_ref {
                    reference.validate()?;
                }
            }
            Self::Selector(WorkspaceCreationSelector::LocalOnly { initial_branch }) => {
                if initial_branch != "main" {
                    return Err(WorkspaceError::source(
                        "/workspace/initialBranch",
                        "local-only workspace must begin on main",
                    ));
                }
            }
            Self::Plan(plan) => {
                validate_id(&plan.workspace_id, "/workspace/workspaceId")?;
                match &plan.creation {
                    ResolvedWorkspaceCreation::Remote {
                        repository,
                        requested_ref,
                        resolved_ref,
                        ..
                    } => {
                        repository.canonical_remote.validate()?;
                        if let Some(reference) = requested_ref {
                            reference.validate()?;
                        }
                        resolved_ref.selected.validate()?;
                        validate_commit(&resolved_ref.commit)?;
                    }
                    ResolvedWorkspaceCreation::LocalOnly { initial_branch }
                        if initial_branch != "main" =>
                    {
                        return Err(WorkspaceError::source(
                            "/workspace/creation/initialBranch",
                            "local-only workspace must begin on main",
                        ));
                    }
                    ResolvedWorkspaceCreation::LocalOnly { .. } => {}
                }
            }
            Self::State(_) | Self::Receipt(_) | Self::Export(_) | Self::Recovery(_) => {}
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GitRemoteKind {
    Https,
    Ssh,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum GitRemote {
    Https { url: String },
    Ssh { url: String },
}

impl GitRemote {
    pub fn parse(kind: GitRemoteKind, url: impl Into<String>) -> Result<Self, WorkspaceError> {
        let remote = match kind {
            GitRemoteKind::Https => Self::Https { url: url.into() },
            GitRemoteKind::Ssh => Self::Ssh { url: url.into() },
        };
        remote.validate()?;
        Ok(remote)
    }

    pub(crate) fn validate(&self) -> Result<(), WorkspaceError> {
        let valid = match self {
            Self::Https { url } => valid_https_remote(url),
            Self::Ssh { url } => valid_ssh_remote(url),
        };
        if valid {
            Ok(())
        } else {
            Err(WorkspaceError::source(
                "/workspace/repository/remote",
                "Git remote must be one credential-free HTTPS or typed SSH remote",
            ))
        }
    }

    #[must_use]
    pub const fn kind(&self) -> GitRemoteKind {
        match self {
            Self::Https { .. } => GitRemoteKind::Https,
            Self::Ssh { .. } => GitRemoteKind::Ssh,
        }
    }

    #[must_use]
    pub fn url(&self) -> &str {
        match self {
            Self::Https { url } | Self::Ssh { url } => url,
        }
    }
}

fn ordinary_remote_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 2048
        && !value.contains(['\\', '?', '#'])
        && !value
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

fn valid_https_remote(value: &str) -> bool {
    if !ordinary_remote_text(value) {
        return false;
    }
    let Some(rest) = value.strip_prefix("https://") else {
        return false;
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return false;
    };
    valid_host_port(authority) && !authority.contains('@') && !path.is_empty()
}

fn valid_ssh_remote(value: &str) -> bool {
    if !ordinary_remote_text(value) {
        return false;
    }
    if let Some(rest) = value.strip_prefix("ssh://") {
        let Some((authority, path)) = rest.split_once('/') else {
            return false;
        };
        if path.is_empty() || authority.matches('@').count() > 1 {
            return false;
        }
        let host = if let Some((user, host)) = authority.split_once('@') {
            if !valid_user(user) {
                return false;
            }
            host
        } else {
            authority
        };
        return valid_host_port(host);
    }
    let Some((user, host_and_path)) = value.split_once('@') else {
        return false;
    };
    let Some((host, path)) = host_and_path.split_once(':') else {
        return false;
    };
    valid_user(user) && valid_host(host) && !path.is_empty() && !path.contains(':')
}

fn valid_user(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub(super) fn valid_host_port(value: &str) -> bool {
    let Some((host, port)) = value.rsplit_once(':') else {
        return valid_host(value);
    };
    valid_host(host)
        && !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port != 0)
}

pub(super) fn valid_host(value: &str) -> bool {
    !value.is_empty()
        && value.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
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

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceRef {
    kind: WorkspaceRefKind,
    value: String,
}

impl WorkspaceRef {
    pub fn new(kind: WorkspaceRefKind, value: impl Into<String>) -> Result<Self, WorkspaceError> {
        let reference = Self {
            kind,
            value: value.into(),
        };
        reference.validate()?;
        Ok(reference)
    }

    pub(crate) fn validate(&self) -> Result<(), WorkspaceError> {
        let valid = match self.kind {
            WorkspaceRefKind::Commit => valid_git_object(&self.value),
            WorkspaceRefKind::PullRequest => {
                !self.value.is_empty()
                    && self.value.len() <= 20
                    && self.value.bytes().all(|byte| byte.is_ascii_digit())
            }
            WorkspaceRefKind::Branch | WorkspaceRefKind::Tag => {
                valid_git_ref(&self.value, self.kind == WorkspaceRefKind::Branch)
            }
            WorkspaceRefKind::RemoteRef => {
                self.value.starts_with("refs/") && valid_git_ref(&self.value, false)
            }
        };
        if valid {
            Ok(())
        } else {
            Err(WorkspaceError::source(
                "/workspace/ref",
                "workspace ref is invalid or could replace the configured repository",
            ))
        }
    }

    #[must_use]
    pub const fn kind(&self) -> WorkspaceRefKind {
        self.kind
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

fn valid_git_object(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_git_ref(value: &str, branch: bool) -> bool {
    if value.is_empty()
        || value.len() > 256
        || value == "@"
        || (branch && value.starts_with('-'))
        || value.starts_with('/')
        || value.ends_with(['/', '.'])
        || value.contains("..")
        || value.contains("//")
        || value.contains("@{")
        || value.contains("://")
        || value.contains(['\\', ':', '~', '^', '?', '*', '['])
        || value
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return false;
    }
    value
        .split('/')
        .all(|segment| !segment.starts_with('.') && !segment.ends_with(".lock"))
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepositoryIdentity {
    canonical_remote: GitRemote,
    #[serde(skip_serializing_if = "Option::is_none")]
    credential_handle: Option<String>,
}

impl RepositoryIdentity {
    pub(crate) fn new(
        canonical_remote: GitRemote,
        credential_handle: Option<String>,
    ) -> Result<Self, WorkspaceError> {
        canonical_remote.validate()?;
        if credential_handle
            .as_deref()
            .is_some_and(|value| !valid_id(value))
        {
            return Err(WorkspaceError::source(
                "/workspace/repository/credential",
                "credential handle is outside the workspace identifier bounds",
            ));
        }
        Ok(Self {
            canonical_remote,
            credential_handle,
        })
    }

    #[must_use]
    pub fn canonical_remote(&self) -> &GitRemote {
        &self.canonical_remote
    }

    #[must_use]
    pub fn credential_handle(&self) -> Option<&str> {
        self.credential_handle.as_deref()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResolvedWorkspaceRef {
    selected: WorkspaceRef,
    commit: String,
}

impl ResolvedWorkspaceRef {
    pub(crate) fn new(selected: WorkspaceRef, commit: String) -> Result<Self, WorkspaceError> {
        selected.validate()?;
        validate_commit(&commit)?;
        Ok(Self { selected, commit })
    }

    #[must_use]
    pub fn selected(&self) -> &WorkspaceRef {
        &self.selected
    }

    #[must_use]
    pub fn commit(&self) -> &str {
        &self.commit
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RefSource {
    Authored,
    AdvertisedDefault,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "mode",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum WorkspaceCreationSelector {
    Remote {
        repository: RepositoryIdentity,
        #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
        requested_ref: Option<WorkspaceRef>,
        #[serde(default)]
        submodules: bool,
        #[serde(default)]
        lfs: bool,
    },
    LocalOnly {
        #[serde(rename = "initialBranch")]
        initial_branch: String,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "mode",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ResolvedWorkspaceCreation {
    Remote {
        repository: RepositoryIdentity,
        #[serde(skip_serializing_if = "Option::is_none")]
        requested_ref: Option<WorkspaceRef>,
        resolved_ref: ResolvedWorkspaceRef,
        ref_source: RefSource,
        submodules: bool,
        lfs: bool,
    },
    LocalOnly {
        #[serde(rename = "initialBranch")]
        initial_branch: String,
    },
}

impl ResolvedWorkspaceCreation {
    #[must_use]
    pub const fn is_local_only(&self) -> bool {
        matches!(self, Self::LocalOnly { .. })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceDurability {
    Durable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PushPolicy {
    ConfiguredRemote,
    DisabledUntilUserConfigures,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspacePlan {
    workspace_id: String,
    runtime_path: String,
    creation: ResolvedWorkspaceCreation,
    durability: WorkspaceDurability,
    push_policy: PushPolicy,
}

impl WorkspacePlan {
    pub(crate) fn new(
        workspace_id: String,
        creation: ResolvedWorkspaceCreation,
    ) -> Result<Self, WorkspaceError> {
        let push_policy = if creation.is_local_only() {
            PushPolicy::DisabledUntilUserConfigures
        } else {
            PushPolicy::ConfiguredRemote
        };
        let plan = Self {
            workspace_id,
            runtime_path: "/workspace".to_owned(),
            creation,
            durability: WorkspaceDurability::Durable,
            push_policy,
        };
        schema::validate("WorkspacePlan", &plan)?;
        Ok(plan)
    }

    /// Bind a new acquisition to an existing environment's stable workspace
    /// identity without changing its resolved source or commit.
    pub fn for_workspace(&self, workspace_id: impl Into<String>) -> Result<Self, WorkspaceError> {
        Self::new(workspace_id.into(), self.creation.clone())
    }

    #[must_use]
    pub fn workspace_id(&self) -> &str {
        &self.workspace_id
    }

    #[must_use]
    pub fn runtime_path(&self) -> &str {
        &self.runtime_path
    }

    #[must_use]
    pub fn creation(&self) -> &ResolvedWorkspaceCreation {
        &self.creation
    }

    #[must_use]
    pub const fn push_policy(&self) -> PushPolicy {
        self.push_policy
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceStateKind {
    Absent,
    Materializing,
    Ready,
    Recovering,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceState {
    pub workspace_id: String,
    pub state: WorkspaceStateKind,
    pub head_ref: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_commit: Option<String>,
    pub unborn: bool,
    pub dirty: bool,
    pub durability: WorkspaceDurability,
    pub observed_at: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceOperation {
    Clone,
    Initialize,
    Reuse,
    Recreate,
    Reset,
    Export,
    Recover,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceReceipt {
    pub receipt_id: String,
    pub workspace_id: String,
    pub operation: WorkspaceOperation,
    pub state_digest: Digest,
    pub ownership_id: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExportDestinationKind {
    Patch,
    Bundle,
    Archive,
    Remote,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceExport {
    pub export_id: String,
    pub workspace_id: String,
    pub head_ref: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_commit: Option<String>,
    pub unborn: bool,
    pub content_digest: Digest,
    pub created_at: String,
    pub destination_kind: ExportDestinationKind,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceRecovery {
    pub recovery_id: String,
    pub workspace_id: String,
    pub source_receipt_id: String,
    pub actions: Vec<String>,
    pub destructive: bool,
}

pub(crate) fn validate_id(value: &str, field: &'static str) -> Result<(), WorkspaceError> {
    if valid_id(value) {
        Ok(())
    } else {
        Err(WorkspaceError::source(
            field,
            "workspace identifier is outside the frozen contract bounds",
        ))
    }
}

fn valid_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

pub(crate) fn validate_commit(value: &str) -> Result<(), WorkspaceError> {
    if valid_git_object(value) {
        Ok(())
    } else {
        Err(WorkspaceError::reference(
            "/workspace/resolvedRef/commit",
            "resolved Git commit is not a complete object ID",
        ))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::WorkspaceContract;

    #[test]
    fn every_frozen_root_shape_round_trips_strictly() {
        let values = [
            json!({"mode": "local-only", "initialBranch": "main"}),
            json!({
                "workspaceId": "workspace-1",
                "state": "ready",
                "headRef": "main",
                "headCommit": "0123456789abcdef0123456789abcdef01234567",
                "unborn": false,
                "dirty": true,
                "durability": "durable",
                "observedAt": "2026-08-22T12:00:00Z"
            }),
            json!({
                "receiptId": "receipt-1",
                "workspaceId": "workspace-1",
                "operation": "reuse",
                "stateDigest": format!("sha256:{}", "a".repeat(64)),
                "ownershipId": "ownership-1"
            }),
            json!({
                "exportId": "export-1",
                "workspaceId": "workspace-1",
                "headRef": "main",
                "unborn": true,
                "contentDigest": format!("sha256:{}", "b".repeat(64)),
                "createdAt": "2026-08-22T12:00:00Z",
                "destinationKind": "bundle"
            }),
            json!({
                "recoveryId": "recovery-1",
                "workspaceId": "workspace-1",
                "sourceReceiptId": "receipt-1",
                "actions": ["inspect", "resume"],
                "destructive": false
            }),
        ];
        for value in values {
            let decoded = WorkspaceContract::from_json(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(decoded).unwrap(), value);
        }
    }

    #[test]
    fn unknown_fields_and_contradictory_head_state_are_rejected() {
        let unknown = json!({
            "mode": "local-only",
            "initialBranch": "main",
            "hostCheckout": "C:\\private\\sentinel"
        });
        assert!(WorkspaceContract::from_json(unknown).is_err());
        let contradictory = json!({
            "workspaceId": "workspace-1",
            "state": "ready",
            "headRef": "main",
            "unborn": false,
            "dirty": false,
            "durability": "durable",
            "observedAt": "2026-08-22T12:00:00Z"
        });
        assert!(WorkspaceContract::from_json(contradictory).is_err());
    }
}
