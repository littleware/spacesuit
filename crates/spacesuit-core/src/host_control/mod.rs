mod admission;
mod enforcement;
mod error;
mod identity;
mod init;
mod journal;
mod lock;
mod output;
mod ownership;

pub use admission::{
    AdmissionDisposition, AdmissionEvidence, AdmissionGateState, AdmissionObservation,
    AdmissionPermit, AdmissionQuiescence, AdmissionSnapshot, AdmissionSupervisor,
    CurrentAdmissionContext, InstallerDisposition, NamespaceChangeDisposition,
    NetworkAdmissionDecision, NetworkNamespaceAdmissionBinding, ObservationLoss, WorkloadGate,
    WorkloadNetworkAuthority,
};
pub use enforcement::EnforcementState;
pub use error::{ErrorCategory, HostControlError, HostControlErrorCode};
pub use identity::Id;
pub use init::{
    GitRemote, GitRemoteKind, INIT_TEMPLATE_ID, INIT_TEMPLATE_OPERATION_VALUE,
    INIT_TEMPLATE_VERSION, InitInput, InitSource, InitializationFileManifest,
    InitializationManifest, InitializationOperationResult, InitializationPreview,
    InitializationResultKind, WorkspaceRef, WorkspaceRefKind, apply as apply_initialization,
    preview as preview_initialization,
};
pub use journal::{Journal, JournalEvent, JournalRecord, ProviderDisposition, TerminalDisposition};
pub use lock::{LockRecord, LockScope, LockState, ScopeLock};
pub use output::{
    MACHINE_SCHEMA, MachineEnvelope, OperationOutcome, OperationStatus, ProcessDisposition,
    ProcessOperationResult,
};
pub use ownership::{OwnershipProof, require_exact_ownership, require_same_ownership_lineage};

pub(crate) use identity::derived_project_id;

#[cfg(test)]
pub(crate) mod test_support {
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(1);

    pub struct TestDirectory(PathBuf);

    impl TestDirectory {
        pub fn new() -> Self {
            Self::new_in(
                &std::env::temp_dir()
                    .canonicalize()
                    .expect("temporary directory is available"),
            )
        }

        pub fn new_in(parent: &Path) -> Self {
            let serial = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
            fs::create_dir_all(parent).expect("test directory parent is available");
            let path = parent.join(format!(
                "spacesuit-wp003-test-{}-{serial}",
                std::process::id()
            ));
            fs::create_dir(&path).expect("test directory is unique");
            Self(path)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
