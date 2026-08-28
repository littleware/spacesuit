use clap::{Args, ValueEnum};
use spacesuit_core::{
    host_control::{
        GitRemote, HostControlError, InitBackend, InitBackendProduct, InitInput, InitSource,
        WorkspaceRef, WorkspaceRefKind, apply_initialization, preview_initialization,
    },
    process::NativeCommand,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum RefKind {
    Branch,
    Tag,
    Commit,
    RemoteRef,
    PullRequest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum BackendProduct {
    DockerDesktop,
    #[value(name = "orbstack")]
    OrbStack,
}

impl From<BackendProduct> for InitBackendProduct {
    fn from(value: BackendProduct) -> Self {
        match value {
            BackendProduct::DockerDesktop => Self::DockerDesktop,
            BackendProduct::OrbStack => Self::OrbStack,
        }
    }
}

impl From<RefKind> for WorkspaceRefKind {
    fn from(value: RefKind) -> Self {
        match value {
            RefKind::Branch => Self::Branch,
            RefKind::Tag => Self::Tag,
            RefKind::Commit => Self::Commit,
            RefKind::RemoteRef => Self::RemoteRef,
            RefKind::PullRequest => Self::PullRequest,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct InitCommand {
    /// Initialize a local-only workspace instead of using Git origin.
    #[arg(long)]
    local_only: bool,

    /// Override the locally derived Git reference kind.
    #[arg(
        long,
        value_enum,
        requires = "reference",
        conflicts_with = "local_only"
    )]
    ref_kind: Option<RefKind>,

    /// Override the locally derived Git reference value.
    #[arg(long, requires = "ref_kind", conflicts_with = "local_only")]
    reference: Option<String>,

    /// Select Docker Desktop or OrbStack instead of detecting the active context.
    #[arg(long, value_enum)]
    backend: Option<BackendProduct>,

    /// Select an exact Docker context instead of using the backend default or active context.
    #[arg(long)]
    context: Option<String>,
}

impl InitCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let project_root = std::env::current_dir()
            .map_err(|_| HostControlError::initialization_source_invalid())?;
        let source = self.resolve_source(&project_root)?;
        let backend = self.resolve_backend(&project_root)?;
        let result = apply_resolved(&project_root, source, backend)?;
        println!(
            "{}",
            serde_json::to_string(&result).expect("initialization result always serializes")
        );
        Ok(())
    }

    fn resolve_backend(
        &self,
        project_root: &std::path::Path,
    ) -> Result<InitBackend, HostControlError> {
        let context = match (&self.context, self.backend) {
            (Some(context), _) => context.clone(),
            (None, Some(BackendProduct::DockerDesktop)) => "desktop-linux".to_owned(),
            (None, Some(BackendProduct::OrbStack)) => "orbstack".to_owned(),
            (None, None) => run_native(project_root, "docker", ["context", "show"])?,
        };
        let product = self.backend.map(Into::into).unwrap_or_else(|| {
            if context.eq_ignore_ascii_case("orbstack") {
                InitBackendProduct::OrbStack
            } else {
                InitBackendProduct::DockerDesktop
            }
        });
        InitBackend::new(product, context)
    }

    fn resolve_source(
        &self,
        project_root: &std::path::Path,
    ) -> Result<InitSource, HostControlError> {
        if self.local_only {
            return Ok(InitSource::LocalOnly);
        }
        let remote = GitRemote::parse(run_git(project_root, ["remote", "get-url", "origin"])?)?;
        let reference = match (self.ref_kind, self.reference.as_deref()) {
            (Some(kind), Some(value)) => WorkspaceRef::new(kind.into(), value),
            (None, None) => {
                match run_git(project_root, ["symbolic-ref", "--quiet", "--short", "HEAD"]) {
                    Ok(branch) => WorkspaceRef::new(WorkspaceRefKind::Branch, branch),
                    Err(_) => WorkspaceRef::new(
                        WorkspaceRefKind::Commit,
                        run_git(project_root, ["rev-parse", "--verify", "HEAD"])?,
                    ),
                }
            }
            _ => Err(HostControlError::initialization_source_invalid()),
        }?;
        Ok(InitSource::Remote { remote, reference })
    }
}

pub(crate) fn apply_resolved(
    project_root: &std::path::Path,
    source: InitSource,
    backend: InitBackend,
) -> Result<spacesuit_core::host_control::InitializationOperationResult, HostControlError> {
    let input = InitInput {
        project_root: project_root.to_owned(),
        source,
        backend,
    };
    let preview = preview_initialization(&input)?;
    apply_initialization(&input, preview)
}

fn run_git<const N: usize>(
    project_root: &std::path::Path,
    arguments: [&str; N],
) -> Result<String, HostControlError> {
    run_native(project_root, "git", arguments)
}

fn run_native<const N: usize>(
    project_root: &std::path::Path,
    program: &str,
    arguments: [&str; N],
) -> Result<String, HostControlError> {
    let mut command = NativeCommand::new(program)?
        .args(arguments)
        .current_dir(project_root);
    if let Some(path) = std::env::var_os("PATH") {
        command = command.env("PATH", path);
    }
    #[cfg(windows)]
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        command = command.env("SystemRoot", system_root);
    }
    let outcome = command
        .run()
        .map_err(|_| HostControlError::initialization_source_invalid())?;
    if outcome.exit_code != Some(0) || outcome.stdout_truncated || outcome.stderr_truncated {
        return Err(HostControlError::initialization_source_invalid());
    }
    let value = std::str::from_utf8(&outcome.stdout)
        .map_err(|_| HostControlError::initialization_source_invalid())?
        .trim();
    if value.is_empty() {
        Err(HostControlError::initialization_source_invalid())
    } else {
        Ok(value.to_owned())
    }
}
