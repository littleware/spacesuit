mod compile;
mod contract;
pub mod credentials;
mod error;
pub mod git;
mod schema;

pub use compile::{
    PreparedWorkspace, RemoteRefResolution, RemoteWorkspaceIntent, prepare_workspace,
};
pub use contract::{
    ExportDestinationKind, GitRemote, GitRemoteKind, PushPolicy, RefSource, RepositoryIdentity,
    ResolvedWorkspaceCreation, ResolvedWorkspaceRef, WorkspaceContract, WorkspaceCreationSelector,
    WorkspaceDurability, WorkspaceExport, WorkspaceOperation, WorkspacePlan, WorkspaceReceipt,
    WorkspaceRecovery, WorkspaceRef, WorkspaceRefKind, WorkspaceState, WorkspaceStateKind,
};
pub use error::{WorkspaceError, WorkspaceErrorCode};
pub use schema::PUBLIC_SCHEMA;

pub(crate) use contract::{validate_commit, validate_id};
