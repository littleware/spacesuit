use crate::configuration::{ComponentKind, ConfigurationDocument, Digest, ResolvedPlan};
use serde::{Deserialize, Serialize};

use super::{
    GitRemote, RefSource, RepositoryIdentity, ResolvedWorkspaceCreation, ResolvedWorkspaceRef,
    WorkspaceError, WorkspacePlan, WorkspaceRef, validate_commit, validate_id,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    content = "workspace",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum PreparedWorkspace {
    Local(WorkspacePlan),
    Remote(RemoteWorkspaceIntent),
}

impl PreparedWorkspace {
    /// Recheck a captured selector before credential, network or storage I/O.
    pub fn validate_source(&self) -> Result<(), WorkspaceError> {
        match self {
            Self::Local(plan) => {
                let expected = WorkspacePlan::new(
                    plan.workspace_id().to_owned(),
                    ResolvedWorkspaceCreation::LocalOnly {
                        initial_branch: "main".to_owned(),
                    },
                )?;
                if *plan != expected {
                    return Err(WorkspaceError::source(
                        "/workspace",
                        "local acquisition requires the local-only plan",
                    ));
                }
            }
            Self::Remote(intent) => {
                RemoteWorkspaceIntent::new(
                    intent.workspace_id(),
                    intent.repository().canonical_remote().clone(),
                    intent.repository().credential_handle().map(str::to_owned),
                    intent.requested_ref().cloned(),
                    intent.submodules(),
                    intent.lfs(),
                )?
                .with_clone_depth(intent.shallow(), intent.depth())?;
            }
        }
        Ok(())
    }

    /// Validate a private prepared input using the same configuration mapping.
    pub fn validate_for(
        &self,
        configuration: &ConfigurationDocument,
    ) -> Result<(), WorkspaceError> {
        let expected = workspace_from_configuration(configuration, self.workspace_id().to_owned())?;
        if self != &expected {
            return Err(WorkspaceError::source(
                "/workspace",
                "prepared workspace differs from configuration",
            ));
        }
        Ok(())
    }

    /// Select a source ref without changing the registered repository or its
    /// credential. Local workspaces cannot accept a remote source override.
    pub fn with_source_ref(
        mut self,
        reference: Option<&WorkspaceRef>,
    ) -> Result<Self, WorkspaceError> {
        if let Some(reference) = reference {
            reference.validate()?;
            let Self::Remote(intent) = &mut self else {
                return Err(WorkspaceError::source(
                    "/workspace/ref",
                    "a source ref requires a remote workspace",
                ));
            };
            intent.requested_ref = Some(reference.clone());
        }
        Ok(self)
    }

    #[must_use]
    pub fn workspace_id(&self) -> &str {
        match self {
            Self::Local(plan) => plan.workspace_id(),
            Self::Remote(intent) => intent.workspace_id(),
        }
    }

    #[must_use]
    pub const fn local_plan(&self) -> Option<&WorkspacePlan> {
        match self {
            Self::Local(plan) => Some(plan),
            Self::Remote(_) => None,
        }
    }

    #[must_use]
    pub const fn remote_intent(&self) -> Option<&RemoteWorkspaceIntent> {
        match self {
            Self::Local(_) => None,
            Self::Remote(intent) => Some(intent),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoteWorkspaceIntent {
    workspace_id: String,
    repository: RepositoryIdentity,
    requested_ref: Option<WorkspaceRef>,
    shallow: bool,
    depth: u32,
    submodules: bool,
    lfs: bool,
}

impl RemoteWorkspaceIntent {
    pub fn new(
        workspace_id: impl Into<String>,
        remote: GitRemote,
        credential_handle: Option<String>,
        requested_ref: Option<WorkspaceRef>,
        submodules: bool,
        lfs: bool,
    ) -> Result<Self, WorkspaceError> {
        let workspace_id = workspace_id.into();
        validate_id(&workspace_id, "/workspace/workspaceId")?;
        if let Some(reference) = &requested_ref {
            reference.validate()?;
        }
        Ok(Self {
            workspace_id,
            repository: RepositoryIdentity::new(remote, credential_handle)?,
            requested_ref,
            shallow: false,
            depth: 1,
            submodules,
            lfs,
        })
    }

    pub fn with_clone_depth(mut self, shallow: bool, depth: u32) -> Result<Self, WorkspaceError> {
        if depth == 0 {
            return Err(WorkspaceError::source(
                "/workspace/depth",
                "clone depth must be at least one",
            ));
        }
        self.shallow = shallow;
        self.depth = depth;
        Ok(self)
    }

    #[must_use]
    pub fn workspace_id(&self) -> &str {
        &self.workspace_id
    }

    #[must_use]
    pub fn repository(&self) -> &RepositoryIdentity {
        &self.repository
    }

    #[must_use]
    pub fn requested_ref(&self) -> Option<&WorkspaceRef> {
        self.requested_ref.as_ref()
    }

    #[must_use]
    pub const fn shallow(&self) -> bool {
        self.shallow
    }

    #[must_use]
    pub const fn depth(&self) -> u32 {
        self.depth
    }

    #[must_use]
    pub const fn submodules(&self) -> bool {
        self.submodules
    }

    #[must_use]
    pub const fn lfs(&self) -> bool {
        self.lfs
    }

    pub fn resolve(
        &self,
        resolution: RemoteRefResolution,
    ) -> Result<WorkspacePlan, WorkspaceError> {
        let valid_source = match (&self.requested_ref, resolution.source) {
            (Some(requested), RefSource::Authored) => requested == &resolution.selected,
            (None, RefSource::AdvertisedDefault) => true,
            _ => false,
        };
        if !valid_source {
            return Err(WorkspaceError::source(
                "/workspace/ref",
                "resolved ref provenance does not match the authored selector",
            ));
        }
        let creation = ResolvedWorkspaceCreation::Remote {
            repository: self.repository.clone(),
            requested_ref: self.requested_ref.clone(),
            resolved_ref: ResolvedWorkspaceRef::new(resolution.selected, resolution.commit)?,
            ref_source: resolution.source,
            submodules: self.submodules,
            lfs: self.lfs,
        };
        WorkspacePlan::new(self.workspace_id.clone(), creation)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteRefResolution {
    selected: WorkspaceRef,
    commit: String,
    source: RefSource,
}

impl RemoteRefResolution {
    pub fn new(
        selected: WorkspaceRef,
        commit: impl Into<String>,
        source: RefSource,
    ) -> Result<Self, WorkspaceError> {
        let commit = commit.into();
        validate_commit(&commit)?;
        Ok(Self {
            selected,
            commit,
            source,
        })
    }

    #[must_use]
    pub fn selected(&self) -> &WorkspaceRef {
        &self.selected
    }

    #[must_use]
    pub fn commit(&self) -> &str {
        &self.commit
    }

    #[must_use]
    pub const fn source(&self) -> RefSource {
        self.source
    }
}

pub fn prepare_workspace(
    configuration: &ConfigurationDocument,
    resolved_plan: &ResolvedPlan,
) -> Result<PreparedWorkspace, WorkspaceError> {
    if !resolved_plan.binds_configuration(configuration) {
        return Err(WorkspaceError::source(
            "/resolvedPlan",
            "resolved plan is bound to a different configuration",
        ));
    }
    let component = resolved_plan.component_plan(ComponentKind::Workspace);
    if component.interface_id() != "IFC-WORKSPACE-MANAGED-STATE-001"
        || component.contract_version() != "1.0.0"
    {
        return Err(WorkspaceError::source(
            "/resolvedPlan/componentPlans/workspace",
            "workspace component plan uses an unsupported contract",
        ));
    }
    workspace_from_configuration(
        configuration,
        derived_workspace_id(configuration.project_id(), component.plan_digest())?,
    )
}

fn workspace_from_configuration(
    configuration: &ConfigurationDocument,
    workspace_id: String,
) -> Result<PreparedWorkspace, WorkspaceError> {
    validate_id(&workspace_id, "/workspace/workspaceId")?;
    let raw: RawWorkspace = serde_json::from_value(
        configuration
            .resolved_value()
            .get("workspace")
            .cloned()
            .ok_or_else(|| {
                WorkspaceError::source(
                    "/workspace",
                    "validated configuration has no workspace definition",
                )
            })?,
    )
    .map_err(|_| {
        WorkspaceError::source(
            "/workspace",
            "workspace definition could not be decoded into the frozen contract",
        )
    })?;

    match raw {
        RawWorkspace::LocalOnly => Ok(PreparedWorkspace::Local(WorkspacePlan::new(
            workspace_id,
            ResolvedWorkspaceCreation::LocalOnly {
                initial_branch: "main".to_owned(),
            },
        )?)),
        RawWorkspace::Remote {
            repository,
            reference,
            shallow,
            depth,
            submodules,
            lfs,
        } => {
            repository.remote.validate()?;
            if let Some(reference) = &reference {
                reference.validate()?;
            }
            let credential_handle = match repository.credential {
                Some(credential) if credential.kind == "credential" => Some(credential.id),
                Some(_) => {
                    return Err(WorkspaceError::source(
                        "/workspace/repository/credential/kind",
                        "workspace credential handle has the wrong kind",
                    ));
                }
                None => None,
            };
            if let Some(handle) = &credential_handle {
                validate_id(handle, "/workspace/repository/credential/id")?;
            }
            Ok(PreparedWorkspace::Remote(
                RemoteWorkspaceIntent::new(
                    workspace_id,
                    repository.remote,
                    credential_handle,
                    reference,
                    submodules,
                    lfs,
                )?
                .with_clone_depth(shallow, depth)?,
            ))
        }
    }
}

fn derived_workspace_id(
    project_id: &str,
    component_plan_digest: &Digest,
) -> Result<String, WorkspaceError> {
    let digest = Digest::of_json(&serde_json::json!({
        "projectId": project_id,
        "componentPlanDigest": component_plan_digest,
        "runtimePath": "/workspace",
    }))
    .map_err(|_| {
        WorkspaceError::storage(
            "/workspace/workspaceId",
            "workspace identity could not be canonicalized",
        )
    })?;
    Ok(format!("w-{}", &digest.as_str()[7..31]))
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case", deny_unknown_fields)]
enum RawWorkspace {
    LocalOnly,
    Remote {
        repository: RawRepository,
        #[serde(rename = "ref")]
        reference: Option<WorkspaceRef>,
        #[serde(default)]
        shallow: bool,
        #[serde(default = "default_clone_depth")]
        depth: u32,
        #[serde(default)]
        submodules: bool,
        #[serde(default)]
        lfs: bool,
    },
}

const fn default_clone_depth() -> u32 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRepository {
    remote: GitRemote,
    credential: Option<RawOpaqueHandle>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOpaqueHandle {
    kind: String,
    id: String,
}

#[cfg(test)]
mod tests {
    use crate::configuration::{ConfigurationDocument, compile_test_plan};

    use super::{PreparedWorkspace, RemoteRefResolution, prepare_workspace};
    use crate::workspace::{
        GitRemote, GitRemoteKind, RefSource, WorkspaceContract, WorkspaceErrorCode, WorkspaceRef,
        WorkspaceRefKind,
    };

    const MINIMAL: &str =
        include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml");

    fn configuration(source: &str) -> ConfigurationDocument {
        ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap()
    }

    #[test]
    fn local_only_plan_is_exact_deterministic_and_strict() {
        let configuration = configuration(MINIMAL);
        let resolved = compile_test_plan(&configuration);
        let first = prepare_workspace(&configuration, &resolved).unwrap();
        let second = prepare_workspace(&configuration, &resolved).unwrap();
        assert_eq!(first, second);
        let plan = first.local_plan().unwrap();
        assert_eq!(plan.runtime_path(), "/workspace");
        assert!(plan.creation().is_local_only());

        let value = serde_json::to_value(plan).unwrap();
        assert!(matches!(
            WorkspaceContract::from_json(value.clone()).unwrap(),
            WorkspaceContract::Plan(_)
        ));
        let mut unknown = value;
        unknown["hostCheckout"] = serde_json::json!("C:\\private\\repo");
        assert_eq!(
            WorkspaceContract::from_json(unknown).unwrap_err().code,
            WorkspaceErrorCode::SourceInvalid
        );
    }

    #[test]
    fn unrelated_configuration_changes_reuse_the_workspace_identity() {
        let first_configuration = configuration(MINIMAL);
        let first_resolved = compile_test_plan(&first_configuration);
        let first = prepare_workspace(&first_configuration, &first_resolved).unwrap();

        let changed = MINIMAL.replace(
            "codex: {personalInstructions: false}",
            "codex:\n  personalInstructions: false\n  configuration:\n    model_reasoning_effort: high",
        );
        let second_configuration = configuration(&changed);
        let second_resolved = compile_test_plan(&second_configuration);
        assert_ne!(
            first_configuration.configuration_digest(),
            second_configuration.configuration_digest()
        );
        let second = prepare_workspace(&second_configuration, &second_resolved).unwrap();

        assert_eq!(first.workspace_id(), second.workspace_id());
    }

    #[test]
    fn remote_intent_requires_matching_explicit_resolution() {
        let remote = MINIMAL.replace("\r\n", "\n").replace(
            "workspace:\n  mode: local-only",
            "workspace:\n  mode: remote\n  repository:\n    remote:\n      kind: https\n      url: https://example.test/owner/repo.git\n  ref:\n    kind: branch\n    value: main\n  submodules: false\n  lfs: false",
        );
        let configuration = configuration(&remote);
        let resolved = compile_test_plan(&configuration);
        let PreparedWorkspace::Remote(intent) =
            prepare_workspace(&configuration, &resolved).unwrap()
        else {
            panic!("remote configuration did not create a remote intent");
        };
        let mismatch = RemoteRefResolution::new(
            WorkspaceRef::new(WorkspaceRefKind::Branch, "different").unwrap(),
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            RefSource::Authored,
        )
        .unwrap();
        assert_eq!(
            intent.resolve(mismatch).unwrap_err().code,
            WorkspaceErrorCode::SourceInvalid
        );
        let exact = RemoteRefResolution::new(
            WorkspaceRef::new(WorkspaceRefKind::Branch, "main").unwrap(),
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            RefSource::Authored,
        )
        .unwrap();
        assert!(!intent.resolve(exact).unwrap().creation().is_local_only());
    }

    #[test]
    fn filesystem_remotes_and_repository_bearing_refs_fail_before_io() {
        for value in [
            r"C:\repo",
            "C:/repo",
            "/srv/repo",
            "./repo",
            "../repo",
            r"\\server\share\repo",
            r"\\?\C:\repo",
            "file:///srv/repo",
        ] {
            assert!(
                GitRemote::parse(GitRemoteKind::Https, value).is_err(),
                "{value}"
            );
            assert!(
                GitRemote::parse(GitRemoteKind::Ssh, value).is_err(),
                "{value}"
            );
        }
        for value in ["https://other.test/repo", "user@host:repo", "../main"] {
            assert!(WorkspaceRef::new(WorkspaceRefKind::Branch, value).is_err());
        }
        assert!(WorkspaceRef::new(WorkspaceRefKind::RemoteRef, "changes/42").is_err());
        assert!(WorkspaceRef::new(WorkspaceRefKind::RemoteRef, "refs/changes/42/head").is_ok());
    }
}
