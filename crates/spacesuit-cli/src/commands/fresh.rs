use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

use clap::{Args, Subcommand};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::{Digest, ProjectConfigurationOverrides},
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{HostControlError, Id, Journal, JournalEvent, ProviderDisposition},
    operations::{ContractRecordReference, OperationsStore},
    runtime_control::{
        DeleteClaim, DeleteHostResult, FreshClaim, FreshHostRegistration, FreshTemplateCapability,
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerErrorCode, RuntimeControllerQuota,
    },
    workspace::{WorkspacePlan, WorkspaceRef},
};
use spacesuit_provider_docker::{
    AppServerProcess, CodexRuntimeIdentity, DockerControllerAdminRequest as Request,
    DockerControllerAdminResponse as Response, DockerDesktopSshReady, DockerFreshHostResult,
};

use super::{CommandError, foundation, radio, runtime};

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub(crate) struct FreshCommand {
    #[command(subcommand)]
    action: FreshAction,
}

#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
enum FreshAction {
    /// Register one configured repository and launch template on this host.
    Register {
        #[arg(long, value_parser = super::native_path::parse)]
        project: PathBuf,
        #[arg(long, value_parser = parse_id)]
        template_id: Id,
        #[arg(long, default_value_t = 8)]
        max_environments: u32,
        #[arg(long, default_value_t = 4)]
        max_running_environments: u32,
    },
    /// Serve registered Fresh and confirmed Delete requests until interrupted.
    Enable,
    /// Revoke Fresh admission without stopping existing environments.
    Disable,
    /// Report the locally registered template count and generation.
    Status,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Template {
    root: PathBuf,
    capability: FreshTemplateCapability,
}

impl Template {
    fn for_project(
        prepared: &foundation::PreparedProject,
        template_id: Id,
        project_quota: RuntimeControllerQuota,
        target: &Digest,
    ) -> Result<Self, CommandError> {
        validate_fresh_configuration(prepared)?;
        let project_id = Id::new(prepared.configuration.project_id())?;
        let template_revision = Self::revision(
            &project_id,
            &template_id,
            &prepared.canonical_root,
            target,
            project_quota,
        )?;
        let value: serde_json::Value =
            serde_json::from_slice(&prepared.configuration.canonical_bytes()?)
                .map_err(|_| invalid())?;
        let configured_ref = value
            .pointer("/workspace/repository/ref")
            .and_then(serde_json::Value::as_str)
            .map(parse_ref)
            .transpose()?;
        Ok(Self {
            root: prepared.canonical_root.clone(),
            capability: FreshTemplateCapability {
                project_id,
                template_id,
                template_revision,
                project_quota,
                configured_ref,
            },
        })
    }

    fn revision(
        project_id: &Id,
        template_id: &Id,
        root: &std::path::Path,
        target: &Digest,
        project_quota: RuntimeControllerQuota,
    ) -> Result<Digest, CommandError> {
        Ok(Digest::of_json(&serde_json::json!({
            "project": project_id,
            "template": template_id,
            "root": root,
            "target": target,
            "quota": project_quota,
        }))?)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Registration {
    generation: u64,
    target: Digest,
    templates: Vec<Template>,
}

fn invalid() -> CommandError {
    HostControlError::invalid("Fresh registration or operation no longer matches this host").into()
}

fn validate_fresh_configuration(
    prepared: &foundation::PreparedProject,
) -> Result<(), CommandError> {
    if !prepared.configuration.workspace_is_remote()
        || !prepared.configuration.radio_enabled()
        || prepared.configuration.private_engine_access() != "deny"
    {
        return Err(invalid());
    }
    runtime::validate_activation_configuration(&prepared.configuration, false)
}

pub(crate) fn parse_id(value: &str) -> Result<Id, HostControlError> {
    Id::new(value)
}
fn native_root() -> Result<PathBuf, CommandError> {
    Ok(radio::radio_system_root()?.join("fresh"))
}
fn lock(name: &str) -> Result<File, CommandError> {
    let root = native_root()?;
    fs::create_dir_all(&root).map_err(|_| invalid())?;
    let metadata = fs::symlink_metadata(&root).map_err(|_| invalid())?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).map_err(|_| invalid())?;
    }
    let path = root.join(name);
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file() || m.file_type().is_symlink()) {
        return Err(invalid());
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| invalid())?;
    file.try_lock()
        .map_err(|_| HostControlError::invalid("another Fresh host operation is active"))?;
    Ok(file)
}

fn read_registration() -> Result<Option<Registration>, CommandError> {
    let mut path = native_root()?.join("registration.json");
    if !path.exists() {
        path = native_root()?.join("registration.previous");
        if !path.exists() {
            return Ok(None);
        }
    }
    let metadata = fs::symlink_metadata(&path).map_err(|_| invalid())?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 65536 {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| invalid())?
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    let registration: Registration = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if registration.generation == 0
        || registration.templates.len() > 64
        || registration.target != *runtime::selected_docker_target()?.fingerprint()
    {
        return Err(invalid());
    }
    Ok(Some(registration))
}

fn write_registration(registration: &Registration) -> Result<(), CommandError> {
    let bytes = serde_json::to_vec(registration).map_err(|_| invalid())?;
    if bytes.len() > 65536 || registration.templates.len() > 64 {
        return Err(invalid());
    }
    let root = native_root()?;
    let path = root.join("registration.json");
    let stage = root.join("registration.new");
    let backup = root.join("registration.previous");
    for candidate in [&path, &stage, &backup] {
        if fs::symlink_metadata(candidate).is_ok_and(|m| !m.is_file() || m.file_type().is_symlink())
        {
            return Err(invalid());
        }
    }
    if backup.exists() && !path.exists() {
        fs::rename(&backup, &path).map_err(|_| invalid())?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&stage)
        .map_err(|_| invalid())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|_| invalid())?;
    }
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| invalid())?;
    if backup.exists() {
        fs::remove_file(&backup).map_err(|_| invalid())?;
    }
    if path.exists() {
        fs::rename(&path, &backup).map_err(|_| invalid())?;
    }
    fs::rename(&stage, &path).map_err(|_| invalid())?;
    if backup.exists() {
        fs::remove_file(backup).map_err(|_| invalid())?;
    }
    Ok(())
}

impl Registration {
    fn public(&self) -> Result<FreshHostRegistration, CommandError> {
        Ok(FreshHostRegistration {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: Id::new("local-runtime")?,
            host_id: Id::new("local-host")?,
            host_generation: self.generation,
            target_fingerprint: self.target.clone(),
            templates: self
                .templates
                .iter()
                .map(|t| t.capability.clone())
                .collect(),
        })
    }
}

impl FreshCommand {
    pub(crate) fn run(self) -> Result<(), CommandError> {
        if self.action == FreshAction::Enable {
            return run_worker();
        }
        let _lock = lock("registration.lock")?;
        let current = read_registration()?;
        match self.action {
            FreshAction::Register {
                project,
                template_id,
                max_environments,
                max_running_environments,
            } => {
                let store = OperationsStore::for_current_user()?;
                let _environment_set = store.lock_environment_set()?;
                let prepared = foundation::prepare_project(
                    &project,
                    &ProjectConfigurationOverrides::default(),
                )?;
                let mut registration = current.unwrap_or(Registration {
                    generation: 0,
                    target: runtime::selected_docker_target()?.fingerprint().clone(),
                    templates: Vec::new(),
                });
                registration.generation =
                    registration.generation.checked_add(1).ok_or_else(invalid)?;
                let template = Template::for_project(
                    &prepared,
                    template_id,
                    RuntimeControllerQuota {
                        max_environments,
                        max_running_environments,
                    },
                    &registration.target,
                )?;
                registration.templates.retain(|t| {
                    !(t.capability.project_id == template.capability.project_id
                        && t.capability.template_id == template.capability.template_id)
                });
                registration.templates.push(template);
                let public = registration.public()?;
                public.validate()?;
                write_registration(&registration)?;
                match radio::radio_system()?.controller_admin(&Request::RegisterFreshHost {
                    registration: public.clone(),
                })? {
                    Response::FreshHostRegistered {
                        runtime_id,
                        host_id,
                        host_generation,
                    } if runtime_id == public.runtime_id
                        && host_id == public.host_id
                        && host_generation == public.host_generation =>
                    {
                        Ok(())
                    }
                    _ => Err(invalid()),
                }
            }
            FreshAction::Disable => {
                let mut registration = current.ok_or_else(invalid)?;
                let public = registration.public()?;
                registration.generation =
                    registration.generation.checked_add(1).ok_or_else(invalid)?;
                write_registration(&registration)?;
                match radio::radio_system()?.controller_admin(&Request::RevokeFreshHost {
                    runtime_id: public.runtime_id.clone(),
                    host_id: public.host_id.clone(),
                    host_generation: public.host_generation,
                })? {
                    Response::FreshHostRevoked {
                        runtime_id,
                        host_id,
                        host_generation,
                    } if runtime_id == public.runtime_id
                        && host_id == public.host_id
                        && host_generation == public.host_generation =>
                    {
                        Ok(())
                    }
                    _ => Err(invalid()),
                }
            }
            FreshAction::Status => {
                if let Some(current) = current {
                    println!(
                        "Fresh host generation {}: {} registered templates",
                        current.generation,
                        current.templates.len()
                    );
                } else {
                    println!("Fresh host is not registered.");
                }
                Ok(())
            }
            FreshAction::Enable => unreachable!(),
        }
    }
}

fn parse_ref(value: &str) -> Result<WorkspaceRef, CommandError> {
    let (kind, value) = value.split_once(':').ok_or_else(invalid)?;
    let reference: WorkspaceRef =
        serde_json::from_value(serde_json::json!({ "kind": kind, "value": value }))
            .map_err(|_| invalid())?;
    WorkspaceRef::new(reference.kind(), reference.value()).map_err(Into::into)
}

fn run_worker() -> Result<(), CommandError> {
    let _worker = lock("worker.lock")?;
    let registration = read_registration()?.ok_or_else(invalid)?;
    let public = registration.public()?;
    let system = radio::radio_system()?;
    if !matches!(
        system.controller_admin(&Request::RegisterFreshHost {
            registration: public.clone()
        })?,
        Response::FreshHostRegistered { runtime_id, host_id, host_generation } if runtime_id == public.runtime_id && host_id == public.host_id && host_generation == public.host_generation
    ) {
        return Err(invalid());
    }
    loop {
        if read_registration()?.is_none_or(|current| current.generation != registration.generation)
        {
            return Ok(());
        }
        recover_registrations(&registration)?;
        foundation::reconcile_desktop_registrations();
        let response = system.controller_admin(&Request::WaitAndClaimHostOperation {
            runtime_id: public.runtime_id.clone(),
            host_id: public.host_id.clone(),
            host_generation: public.host_generation,
        })?;
        let claim = match response {
            Response::DeleteClaim { claim } => {
                let result = if validate_delete_mapping(&registration, &public, &claim).is_ok()
                    && super::extensions::operations::remove_claimed_environment(
                        &claim,
                        &registration.target,
                    )
                    .is_ok()
                {
                    DeleteHostResult::Deleted
                } else {
                    // A reclaimed operation may already have partial effects.
                    // An absent record or current error is never no-effect proof.
                    DeleteHostResult::Uncertain
                };
                let response = system.controller_admin(&Request::CompleteDeleteEnvironment {
                    fence: claim.fence(),
                    result,
                })?;
                if !matches!(response, Response::DeleteCompleted { .. }) {
                    return Err(invalid());
                }
                if result == DeleteHostResult::Uncertain {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                }
                continue;
            }
            Response::FreshClaim { claim } => *claim,
            Response::FreshEmpty => continue,
            _ => return Err(invalid()),
        };
        // An unreadable prior operation is ambiguous. Only a recovered native
        // pre-launch record can establish that no launcher was started.
        let mut launch_may_have_effects = true;
        let attempt = (|| {
            let template = registration
                .templates
                .iter()
                .find(|template| {
                    template.capability.project_id == claim.project_id
                        && template.capability.template_id == claim.template_id
                        && template.capability.template_revision == claim.template_revision
                })
                .ok_or_else(invalid)?;
            if claim.host_id != public.host_id
                || claim.host_generation != public.host_generation
                || claim.runtime_id != public.runtime_id
            {
                return Err(invalid());
            }
            let mut operation = FreshOperation::begin(
                claim.clone(),
                template.clone(),
                registration.target.clone(),
            )?;
            launch_may_have_effects = operation.launch_started;
            if operation.recover_registration()? {
                return Ok(());
            }
            if claim.cancellation_requested {
                return Err(invalid());
            }
            let mut prepared = operation.prepare()?;
            // Persist before handing work to a child, which may survive this
            // worker or its startup timeout. A single Docker absence snapshot
            // cannot prove that such a launch has no future effects.
            launch_may_have_effects = true;
            operation.mark_launch_started()?;
            prepared.fresh = Some(operation);
            if prepared.configuration.network_control_enabled() {
                foundation::ensure_network_controller(
                    &prepared,
                    &ProjectConfigurationOverrides::default(),
                    &claim.environment_instance_id,
                    false,
                )?;
            } else {
                let mut launched = foundation::activate_prepared_project(
                    prepared,
                    &claim.environment_instance_id,
                    false,
                )?;
                while !launched.retry_fresh_registration()? {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                }
            }
            Ok::<(), CommandError>(())
        })();
        if attempt.is_err() {
            let response = system.controller_admin(&Request::CompleteFreshLaunch {
                fence: claim.fence(),
                result: if launch_may_have_effects {
                    DockerFreshHostResult::Uncertain
                } else {
                    DockerFreshHostResult::NoEffect {
                        error_code: RuntimeControllerErrorCode::Runtime,
                    }
                },
            })?;
            if !matches!(response, Response::FreshCompleted { .. }) {
                return Err(invalid());
            }
        }
    }
}

fn validate_delete_mapping(
    registration: &Registration,
    public: &FreshHostRegistration,
    claim: &DeleteClaim,
) -> Result<(), CommandError> {
    claim.validate()?;
    if claim.runtime_id != public.runtime_id
        || claim.host_id != public.host_id
        || claim.host_generation != public.host_generation
        || public.target_fingerprint != registration.target
        || !registration.templates.iter().any(|template| {
            Some(&template.capability.project_id) == claim.request.project_id.as_ref()
        })
    {
        return Err(invalid());
    }
    Ok(())
}

// Registration can outlive the Controller's Created settlement. These public
// launch facts stay in the existing native operation record until Hub convergence.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FreshRegistration {
    pub(crate) credential: radio::RadioEnvironmentCredential,
    pub(crate) desktop_public_key: Vec<u8>,
    pub(crate) ssh: DockerDesktopSshReady,
    pub(crate) runtime: CodexRuntimeIdentity,
    pub(crate) process: AppServerProcess,
}

impl FreshRegistration {
    pub(crate) fn register(
        &self,
        active: &mut runtime::ActiveDockerEnvironment,
    ) -> Result<radio::RemoteLifecycleRegistration, CommandError> {
        let claim = active.fresh_claim().ok_or_else(invalid)?.clone();
        let operation = FreshOperation::load(
            claim.project_id.as_str(),
            &claim.environment_instance_id,
            &claim.operation_id,
        )?;
        let registration = read_registration()?.ok_or_else(invalid)?;
        operation.validate_registration(&registration, &claim)?;
        radio::register_remote_lifecycle_profile(
            &self.credential,
            claim.project_id.as_str(),
            active,
            &self.process,
            &self.desktop_public_key,
            &self.ssh,
            &self.runtime,
        )
    }
}

fn recover_registrations(registration: &Registration) -> Result<(), CommandError> {
    let store = OperationsStore::for_current_user()?;
    let projects = registration
        .templates
        .iter()
        .map(|template| &template.capability.project_id)
        .collect::<BTreeSet<_>>();
    for project in projects {
        for state in store.environment_states(project)? {
            if let Some(mut active) =
                runtime::recover_fresh_registration(OperationsStore::for_current_user()?, state)?
                && let Ok(_environment_set) = active.lock_fresh_registration()
                && let Some(pending) = active.fresh_registration().cloned()
            {
                // A failed Hub connection leaves the checkpoint for the next pass.
                let _ = pending.register(&mut active);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FreshOperation {
    pub(crate) claim: FreshClaim,
    template: Template,
    target: Digest,
    pub(crate) workspace: Option<WorkspacePlan>,
    launch_started: bool,
}

impl FreshOperation {
    /// An explicit local launch may finish the original retained creation.
    /// Its latest journaled attempt remains the only completion fence; this
    /// does not request a retry or allocate another Fresh identity.
    pub(crate) fn local_recovery_claim(
        previous: &FreshClaim,
        target: &Digest,
    ) -> Result<FreshClaim, CommandError> {
        let operation = Self::load(
            previous.project_id.as_str(),
            &previous.environment_instance_id,
            &previous.operation_id,
        )?;
        operation.validate_local_recovery(
            &read_registration()?.ok_or_else(invalid)?,
            previous,
            target,
        )?;
        Ok(operation.claim)
    }

    fn validate_local_recovery(
        &self,
        registration: &Registration,
        previous: &FreshClaim,
        target: &Digest,
    ) -> Result<(), CommandError> {
        if !self.launch_started
            || &self.target != target
            || !(1..=3).contains(&previous.attempt)
            || !(1..=3).contains(&self.claim.attempt)
            || previous.attempt > self.claim.attempt
            || (previous.attempt == self.claim.attempt)
                != (previous.attempt_idempotency_key == self.claim.attempt_idempotency_key)
            || previous.cancellation_requested
                && (!self.claim.cancellation_requested || previous.attempt != self.claim.attempt)
        {
            return Err(invalid());
        }
        let mut expected = self.claim.clone();
        expected.attempt = previous.attempt;
        expected.attempt_idempotency_key = previous.attempt_idempotency_key.clone();
        expected.cancellation_requested = previous.cancellation_requested;
        if expected != *previous {
            return Err(invalid());
        }
        self.validate_mapping(registration)
    }

    fn recover_registration(&self) -> Result<bool, CommandError> {
        self.validate_mapping(&read_registration()?.ok_or_else(invalid)?)?;
        self.check_claim(true)?;
        let store = OperationsStore::for_current_user()?;
        let environment_set = store.lock_environment_set()?;
        let Some(state) =
            runtime::advance_fresh_registration_attempt(&store, &self.claim, &self.target)?
        else {
            return Ok(false);
        };
        let mut active = runtime::recover_fresh_registration(store, state)?.ok_or_else(invalid)?;
        drop(environment_set);
        let _environment_set = active.lock_fresh_registration()?;
        if let Some(pending) = active.fresh_registration().cloned() {
            // A retry can finish this running realization without preparing a
            // new launch or loading configuration edited during the session.
            pending.register(&mut active)?;
        }
        Ok(true)
    }

    fn mark_launch_started(&mut self) -> Result<(), CommandError> {
        self.check_current_claim()?;
        let store = OperationsStore::for_current_user()?;
        let _environment_set = store.lock_environment_set()?;
        let mut journal =
            store.open_or_create_journal(&self.claim.project_id, &self.claim.environment_id)?;
        self.persist_launch_started(&store, &mut journal)
    }

    fn persist_launch_started(
        &mut self,
        store: &OperationsStore,
        journal: &mut Journal,
    ) -> Result<(), CommandError> {
        self.launch_started = true;
        self.persist(store, journal)
    }

    fn validate_registration(
        &self,
        registration: &Registration,
        claim: &FreshClaim,
    ) -> Result<(), CommandError> {
        // Completion observes the already launched realization. It must not
        // reload configuration or block on edits made during that session.
        let mut expected = self.claim.clone();
        expected.cancellation_requested = claim.cancellation_requested;
        if expected != *claim {
            return Err(invalid());
        }
        self.validate_mapping(registration)
    }

    pub(crate) fn project_quota(&self) -> RuntimeControllerQuota {
        self.template.capability.project_quota
    }

    pub(crate) fn check_current_claim(&self) -> Result<(), CommandError> {
        self.check_claim(false)
    }

    fn check_claim(&self, allow_cancelled: bool) -> Result<(), CommandError> {
        let response =
            radio::radio_system()?.controller_admin(&Request::WaitAndClaimFreshLaunch {
                runtime_id: self.claim.runtime_id.clone(),
                host_id: self.claim.host_id.clone(),
                host_generation: self.claim.host_generation,
            })?;
        match response {
            Response::FreshClaim { claim }
                if *claim == self.claim && (allow_cancelled || !claim.cancellation_requested) =>
            {
                Ok(())
            }
            _ => Err(invalid()),
        }
    }
    fn begin(claim: FreshClaim, template: Template, target: Digest) -> Result<Self, CommandError> {
        let store = OperationsStore::for_current_user()?;
        let _environment_set = store.lock_environment_set()?;
        let mut journal = store.open_or_create_journal(&claim.project_id, &claim.environment_id)?;
        let mut operation = match Self::from_journal(&store, &journal, &claim.operation_id)? {
            Some(mut existing) => {
                let mut expected = existing.claim.clone();
                expected.attempt = claim.attempt;
                expected.attempt_idempotency_key = claim.attempt_idempotency_key.clone();
                expected.cancellation_requested = claim.cancellation_requested;
                if expected != claim || existing.template != template || existing.target != target {
                    return Err(invalid());
                }
                if existing.claim.attempt != claim.attempt {
                    // A new launch attempt resolves its current configured
                    // source. The running realization, if any, lives in the
                    // native environment record and is recovered separately.
                    existing.workspace = None;
                }
                existing.claim = claim;
                existing
            }
            None => {
                journal.append(
                    jiff::Timestamp::now().to_string(),
                    JournalEvent::Intent {
                        operation_id: claim.operation_id.clone(),
                        idempotency_key: claim.creation_idempotency_key.clone(),
                        intent_digest: claim.request_digest.clone(),
                    },
                )?;
                Self {
                    claim,
                    template,
                    target,
                    workspace: None,
                    launch_started: false,
                }
            }
        };
        operation.persist(&store, &mut journal)?;
        Ok(operation)
    }

    fn reference(operation: &Id, digest: Digest) -> Result<ContractRecordReference, CommandError> {
        Ok(ContractRecordReference::new(
            "IFC-HOST-CONTROL-RUNTIME-002",
            "2.0.0",
            "fresh-native-operation",
            operation.as_str(),
            digest,
        )?)
    }

    pub(crate) fn remove_completed(
        store: &OperationsStore,
        journal: &Journal,
        operation: &Id,
    ) -> Result<(), CommandError> {
        if let Some(digest) =
            journal
                .records()
                .iter()
                .rev()
                .find_map(|record| match &record.event {
                    JournalEvent::ProviderObserved {
                        operation_id,
                        receipt_digest: Some(digest),
                        ..
                    } if operation_id == operation => Some(digest.clone()),
                    _ => None,
                })
        {
            store.remove_contract_record(&Self::reference(operation, digest)?)?;
        }
        Ok(())
    }

    fn from_journal(
        store: &OperationsStore,
        journal: &Journal,
        operation: &Id,
    ) -> Result<Option<Self>, CommandError> {
        let digest = journal
            .records()
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                JournalEvent::ProviderObserved {
                    operation_id,
                    receipt_digest: Some(digest),
                    ..
                } if operation_id == operation => Some(digest.clone()),
                _ => None,
            });
        digest
            .map(|digest| {
                serde_json::from_slice(
                    &store.read_contract_record(&Self::reference(operation, digest)?)?,
                )
                .map_err(|_| invalid())
            })
            .transpose()
    }

    pub(crate) fn load(
        project: &str,
        instance: &EnvironmentInstanceId,
        operation: &Id,
    ) -> Result<Self, CommandError> {
        let store = OperationsStore::for_current_user()?;
        let project = Id::new(project)?;
        let environment = Id::new(derive_environment_id(project.as_str(), instance)?)?;
        let journal = store.open_or_create_journal(&project, &environment)?;
        let loaded = Self::from_journal(&store, &journal, operation)?.ok_or_else(invalid)?;
        if loaded.claim.project_id != project
            || loaded.claim.environment_id != environment
            || loaded.claim.environment_instance_id != *instance
        {
            return Err(invalid());
        }
        Ok(loaded)
    }

    pub(crate) fn prepare(&self) -> Result<foundation::PreparedProject, CommandError> {
        let registration = read_registration()?.ok_or_else(invalid)?;
        let prepared = self.prepare_registered(&registration)?;
        self.check_current_claim()?;
        Ok(prepared)
    }

    fn prepare_registered(
        &self,
        registration: &Registration,
    ) -> Result<foundation::PreparedProject, CommandError> {
        self.validate_mapping(registration)?;
        let mut prepared = foundation::prepare_project(
            &self.template.root,
            &ProjectConfigurationOverrides::default(),
        )?;
        if prepared.canonical_root != self.template.root
            || prepared.configuration.project_id() != self.claim.project_id.as_str()
        {
            return Err(invalid());
        }
        validate_fresh_configuration(&prepared)?;
        prepared.fresh = Some(self.clone());
        Ok(prepared)
    }

    fn validate_mapping(&self, registration: &Registration) -> Result<(), CommandError> {
        let public = registration.public()?;
        if registration.generation != self.claim.host_generation
            || registration.target != self.target
            || !registration.templates.contains(&self.template)
            || self.claim.runtime_id != public.runtime_id
            || self.claim.host_id != public.host_id
            || self.claim.project_id != self.template.capability.project_id
            || self.claim.template_id != self.template.capability.template_id
            || self.claim.template_revision != self.template.capability.template_revision
            || self.claim.template_revision
                != Template::revision(
                    &self.template.capability.project_id,
                    &self.template.capability.template_id,
                    &self.template.root,
                    &self.target,
                    self.template.capability.project_quota,
                )?
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub(crate) fn persist(
        &mut self,
        store: &OperationsStore,
        journal: &mut Journal,
    ) -> Result<(), CommandError> {
        let value = serde_json::to_value(&self).map_err(|_| invalid())?;
        let digest = Digest::of_json(&value)?;
        let reference = Self::reference(&self.claim.operation_id, digest.clone())?;
        let previous = journal
            .records()
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                JournalEvent::ProviderObserved {
                    operation_id,
                    receipt_digest: Some(digest),
                    ..
                } if operation_id == &self.claim.operation_id => Some(digest.clone()),
                _ => None,
            });
        if previous.as_ref() == Some(&digest) {
            return Ok(());
        }
        store.write_contract_record(
            &reference,
            &serde_json::to_vec(&value).map_err(|_| invalid())?,
        )?;
        journal.append(
            jiff::Timestamp::now().to_string(),
            JournalEvent::ProviderObserved {
                operation_id: self.claim.operation_id.clone(),
                disposition: ProviderDisposition::Partial,
                receipt_digest: Some(digest),
            },
        )?;
        if let Some(previous) = previous {
            store.remove_contract_record(&Self::reference(&self.claim.operation_id, previous)?)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    struct ProjectDirectory(PathBuf);

    impl ProjectDirectory {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "spacesuit-fresh-project-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join(".devcontainer")).unwrap();
            fs::write(
                root.join(".devcontainer/spacesuit.yaml"),
                "schema_version: '1'\nproject:\n  name: fresh-project\nworkspace:\n  mode: remote\n  repository:\n    url: https://example.invalid/project.git\n    ref: branch:main\ncontainer:\n  engine:\n    host: deny\nradio:\n  enabled: true\n  slack:\n    app_token: env://FRESH_TEST_APP_TOKEN\n    bot_token: env://FRESH_TEST_BOT_TOKEN\n",
            )
            .unwrap();
            Self(fs::canonicalize(root).unwrap())
        }

        fn registered(&self) -> (Registration, FreshOperation) {
            let prepared =
                foundation::prepare_project(&self.0, &ProjectConfigurationOverrides::default())
                    .unwrap();
            let project = Id::new(prepared.configuration.project_id()).unwrap();
            let instance = EnvironmentInstanceId::new("fresh-instance").unwrap();
            let target = Digest::of_text("selected-test-target");
            let template = Template::for_project(
                &prepared,
                Id::new("standard").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 8,
                    max_running_environments: 4,
                },
                &target,
            )
            .unwrap();
            let registration = Registration {
                generation: 2,
                target: target.clone(),
                templates: vec![template.clone()],
            };
            let operation = FreshOperation {
                claim: FreshClaim {
                    operation_id: Id::new("fresh-operation").unwrap(),
                    request_digest: Digest::of_text("test-request"),
                    runtime_id: Id::new("local-runtime").unwrap(),
                    host_id: Id::new("local-host").unwrap(),
                    host_generation: 2,
                    creation_idempotency_key: Id::new("fresh-create").unwrap(),
                    project_id: project.clone(),
                    template_id: template.capability.template_id.clone(),
                    template_revision: template.capability.template_revision.clone(),
                    environment_id: Id::new(
                        derive_environment_id(project.as_str(), &instance).unwrap(),
                    )
                    .unwrap(),
                    environment_instance_id: instance,
                    cancellation_requested: false,
                    attempt: 1,
                    attempt_idempotency_key: Id::new("fresh-create").unwrap(),
                    source_ref: Some(parse_ref("branch:selected-work").unwrap()),
                },
                template,
                target,
                workspace: None,
                launch_started: false,
            };
            (registration, operation)
        }
    }

    impl Drop for ProjectDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // TC-CON-HOST-CONTROL-002: a worker restart cannot convert an outstanding
    // native launcher into a no-effect failure, even before Docker resources exist.
    #[test]
    fn delete_mapping_checks_registered_authority_without_reading_yaml() {
        let project = ProjectDirectory::new();
        let (registration, operation) = project.registered();
        let public = registration.public().unwrap();
        let request = spacesuit_core::runtime_control::RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation:
                spacesuit_core::runtime_control::RuntimeControllerOperation::DeleteEnvironment,
            runtime_id: public.runtime_id.clone(),
            project_id: Some(operation.claim.project_id),
            environment_id: operation.claim.environment_id,
            profile_generation: Some(1),
            expected_environment_generation: Some(1),
            idempotency_key: Id::new("delete-1").unwrap(),
            retain_state: Some(false),
        };
        let claim = DeleteClaim {
            operation_id: Id::new("delete-operation").unwrap(),
            request_digest: request.digest().unwrap(),
            runtime_id: public.runtime_id.clone(),
            host_id: public.host_id.clone(),
            host_generation: public.host_generation,
            request,
            profile_id: Id::new("profile-1").unwrap(),
            resource_set_fingerprint: Digest::of_text("owned-resources"),
        };
        fs::write(
            project.0.join(".devcontainer/spacesuit.yaml"),
            "invalid edited configuration",
        )
        .unwrap();
        validate_delete_mapping(&registration, &public, &claim).unwrap();
        for dimension in ["host", "generation", "project", "target"] {
            let mut crossed = claim.clone();
            let mut registered = registration.clone();
            match dimension {
                "host" => crossed.host_id = Id::new("other-host").unwrap(),
                "generation" => crossed.host_generation += 1,
                "project" => crossed.request.project_id = Some(Id::new("other-project").unwrap()),
                "target" => registered.target = Digest::of_text("other-target"),
                _ => unreachable!(),
            }
            crossed.request_digest = crossed.request.digest().unwrap();
            assert!(
                validate_delete_mapping(&registered, &public, &crossed).is_err(),
                "{dimension}"
            );
        }
    }

    #[test]
    fn local_fresh_recovery_uses_the_latest_journaled_attempt_without_a_retry() {
        let project = ProjectDirectory::new();
        let (registration, mut operation) = project.registered();
        let previous = operation.claim.clone();
        operation.launch_started = true;
        operation.claim.attempt = 3;
        operation.claim.attempt_idempotency_key = Id::new("third-attempt").unwrap();
        let recovered: FreshOperation =
            serde_json::from_slice(&serde_json::to_vec(&operation).unwrap()).unwrap();
        recovered
            .validate_local_recovery(&registration, &previous, &operation.target)
            .unwrap();
        assert_eq!(recovered.claim.attempt, 3);
        assert_eq!(recovered.claim.operation_id, previous.operation_id);
        assert_eq!(recovered.claim.environment_id, previous.environment_id);
        assert_eq!(
            recovered.claim.environment_instance_id,
            previous.environment_instance_id
        );
        assert_eq!(recovered.claim.source_ref, previous.source_ref);
        for dimension in [
            "operation",
            "request",
            "source",
            "environment",
            "host",
            "attempt",
            "target",
        ] {
            let mut crossed = previous.clone();
            let mut target = operation.target.clone();
            match dimension {
                "operation" => crossed.operation_id = Id::new("other-operation").unwrap(),
                "request" => crossed.request_digest = Digest::of_text("other-request"),
                "source" => crossed.source_ref = Some(parse_ref("branch:other").unwrap()),
                "environment" => crossed.environment_id = Id::new("other-environment").unwrap(),
                "host" => crossed.host_generation += 1,
                "attempt" => crossed.attempt = 4,
                "target" => target = Digest::of_text("other-target"),
                _ => unreachable!(),
            }
            assert!(
                recovered
                    .validate_local_recovery(&registration, &crossed, &target)
                    .is_err(),
                "{dimension}"
            );
        }
        let mut changed_key = recovered.claim.clone();
        changed_key.attempt_idempotency_key = Id::new("different-third-attempt").unwrap();
        assert!(
            recovered
                .validate_local_recovery(&registration, &changed_key, &operation.target)
                .is_err()
        );
    }

    #[test]
    fn fresh_launch_start_survives_worker_loss_and_preserves_exact_attempt() {
        let project = ProjectDirectory::new();
        let (registration, mut operation) = project.registered();
        let root = project.0.join("operations");
        let store = OperationsStore::open(&root).unwrap();
        let mut journal = store
            .open_or_create_journal(&operation.claim.project_id, &operation.claim.environment_id)
            .unwrap();
        journal
            .append(
                "2026-09-06T00:00:00Z",
                JournalEvent::Intent {
                    operation_id: operation.claim.operation_id.clone(),
                    idempotency_key: operation.claim.creation_idempotency_key.clone(),
                    intent_digest: operation.claim.request_digest.clone(),
                },
            )
            .unwrap();
        operation.persist(&store, &mut journal).unwrap();
        let before = FreshOperation::from_journal(&store, &journal, &operation.claim.operation_id)
            .unwrap()
            .unwrap();
        assert!(!before.launch_started);
        operation
            .persist_launch_started(&store, &mut journal)
            .unwrap();
        drop(journal);
        drop(store);

        let store = OperationsStore::open(&root).unwrap();
        let journal = store
            .open_or_create_journal(&operation.claim.project_id, &operation.claim.environment_id)
            .unwrap();
        let recovered =
            FreshOperation::from_journal(&store, &journal, &operation.claim.operation_id)
                .unwrap()
                .unwrap();
        assert!(recovered.launch_started);
        assert!(
            store
                .environment_states(&operation.claim.project_id)
                .unwrap()
                .is_empty()
        );
        recovered
            .validate_registration(&registration, &operation.claim)
            .unwrap();
        let mut another_attempt = operation.claim.clone();
        another_attempt.attempt += 1;
        assert!(
            recovered
                .validate_registration(&registration, &another_attempt)
                .is_err()
        );
    }

    // TC-CON-HOST-CONTROL-002: every actual launch reads current YAML while
    // the registration and any explicit source selection keep their authority.
    #[test]
    fn fresh_launch_and_retry_read_current_yaml_under_the_same_registered_mapping() {
        let project = ProjectDirectory::new();
        let (registration, mut operation) = project.registered();
        let prepared = operation.prepare_registered(&registration).unwrap();
        assert_eq!(prepared.fresh.as_ref(), Some(&operation));
        let first_digest = prepared.configuration.configuration_digest().clone();
        let explicit_ref = operation.claim.source_ref.clone();
        let path = project.0.join(".devcontainer/spacesuit.yaml");
        let original = fs::read_to_string(&path).unwrap();
        fs::write(&path, original.replace("branch:main", "branch:changed")).unwrap();
        operation.claim.attempt += 1;
        operation.claim.attempt_idempotency_key = Id::new("retry-current-yaml").unwrap();
        let prepared = operation.prepare_registered(&registration).unwrap();
        assert_ne!(prepared.configuration.configuration_digest(), &first_digest);
        assert_eq!(
            prepared.fresh.as_ref().unwrap().claim.source_ref,
            explicit_ref
        );
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(
                &prepared.configuration.canonical_bytes().unwrap()
            )
            .unwrap()
            .pointer("/workspace/repository/ref")
            .and_then(serde_json::Value::as_str),
            Some("branch:changed")
        );
        let refreshed = Template::for_project(
            &prepared,
            operation.template.capability.template_id.clone(),
            operation.template.capability.project_quota,
            &registration.target,
        )
        .unwrap();
        assert_eq!(
            refreshed.capability.template_revision,
            operation.claim.template_revision
        );
        assert_eq!(
            refreshed.capability.configured_ref,
            Some(parse_ref("branch:changed").unwrap())
        );
        assert_eq!(
            operation.template.capability.configured_ref,
            Some(parse_ref("branch:main").unwrap())
        );
        fs::write(&path, original.replace("enabled: true", "enabled: false")).unwrap();
        assert!(operation.prepare_registered(&registration).is_err());
        fs::write(
            &path,
            original.replace("name: fresh-project", "name: another-project"),
        )
        .unwrap();
        assert!(operation.prepare_registered(&registration).is_err());
    }

    #[test]
    fn fresh_preparation_rejects_changed_registration_authority() {
        let project = ProjectDirectory::new();
        let (registration, operation) = project.registered();
        let mut changed = registration.clone();
        changed.generation += 1;
        assert!(operation.prepare_registered(&changed).is_err());
        changed = registration.clone();
        changed.target = Digest::of_text("another-engine");
        assert!(operation.prepare_registered(&changed).is_err());
        changed = registration.clone();
        changed.templates.clear();
        assert!(operation.prepare_registered(&changed).is_err());

        let replacement = ProjectDirectory::new();
        let mut crossed = operation.clone();
        crossed.template.root = replacement.0.clone();
        changed = registration.clone();
        changed.templates = vec![crossed.template.clone()];
        assert!(crossed.prepare_registered(&changed).is_err());
    }

    #[test]
    fn fresh_running_registration_does_not_read_or_apply_edited_yaml() {
        let project = ProjectDirectory::new();
        let (registration, operation) = project.registered();
        fs::remove_file(project.0.join(".devcontainer/spacesuit.yaml")).unwrap();
        operation
            .validate_registration(&registration, &operation.claim)
            .unwrap();
        let mut cancelled = operation.claim.clone();
        cancelled.cancellation_requested = true;
        operation
            .validate_registration(&registration, &cancelled)
            .unwrap();
        let mut changed_source = operation.claim.clone();
        changed_source.source_ref = None;
        assert!(
            operation
                .validate_registration(&registration, &changed_source)
                .is_err()
        );
        assert!(operation.prepare_registered(&registration).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn fresh_preparation_does_not_change_project_permissions() {
        use std::os::unix::fs::PermissionsExt as _;

        let project = ProjectDirectory::new();
        fs::set_permissions(&project.0, fs::Permissions::from_mode(0o750)).unwrap();
        let before = fs::metadata(&project.0).unwrap().permissions().mode();
        let (registration, operation) = project.registered();
        operation.prepare_registered(&registration).unwrap();
        assert_eq!(
            fs::metadata(&project.0).unwrap().permissions().mode(),
            before
        );
    }
}
