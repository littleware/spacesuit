use clap::{Args, ValueEnum};
use spacesuit_core::host_control::{HostControlError, WorkspaceRefKind};

#[cfg(test)]
use spacesuit_core::host_control::{
    InitInput, InitSource, VerifiedImage, apply_initialization, preview_initialization,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum RefKind {
    Branch,
    Tag,
    Commit,
    RemoteRef,
    PullRequest,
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
}

impl InitCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let _ = self;
        // WP-004 supplies the installed build's verified image compatibility
        // record. There is deliberately no flag or environment-variable
        // escape hatch that could fabricate it.
        Err(HostControlError::installed_image_unverified())
    }
}

#[cfg(test)]
pub(crate) fn apply_resolved(
    project_root: &std::path::Path,
    source: InitSource,
    image: VerifiedImage,
) -> Result<spacesuit_core::host_control::InitializationOperationResult, HostControlError> {
    let input = InitInput {
        project_root: project_root.to_owned(),
        source,
        image,
    };
    let preview = preview_initialization(&input)?;
    apply_initialization(&input, preview)
}
