//! Shared native sequencing uses the installed Controller's existing lifecycle
//! protocol. Exact requests and progress stay in the existing operations store.
use super::{RuntimeInstallation, load, unique_id};
use crate::{
    ControllerAdminRequest, ControllerAdminResponse, ControllerAdministration,
    KubernetesControllerAdministration,
};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    environment::EnvironmentInstanceId,
    host_control::{
        HostControlError, Id, JournalEvent, OwnershipProof, ProviderDisposition,
        TerminalDisposition,
    },
    operations::{
        DestructiveOperation, DurabilityScope, NamedRuntime, OperationsStore, current_timestamp,
    },
    runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerControlRequest,
        RuntimeControllerControlResponse, RuntimeControllerOperation, RuntimeControllerOutcome,
        RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    },
};
use spacesuit_provider_kubernetes::{
    Deployment, InstallationRemovalTargets, KubernetesClient, KubernetesResourceSet,
    KubernetesTarget, NamespaceBinding, NodeRemovalTargets,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentRemoval {
    pub session: EnvironmentInstanceId,
    pub request: RuntimeControllerRequest,
    pub resources: Vec<OwnershipProof>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeRemovalPreview {
    pub name: Id,
    pub runtime_id: Id,
    pub retain_state: bool,
    pub projects: Vec<Id>,
    pub environments: Vec<EnvironmentRemoval>,
    pub namespaces: Vec<NamespaceBinding>,
    pub installation: InstallationRemovalTargets,
    pub nodes: NodeRemovalTargets,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemovalStage {
    ClosingAdmission,
    Environments,
    SystemServices,
    Claims,
    NodeFiles,
    Engine,
    Namespaces,
    StorageConfiguration,
    Complete,
    Retained,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RemovalProgress {
    pub preview: RuntimeRemovalPreview,
    pub stage: RemovalStage,
    completed_environments: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retained_snapshot: Option<RuntimeRemovalPreview>,
}

impl RemovalProgress {
    fn save(
        &self,
        state: &mut RuntimeInstallation,
        store: &OperationsStore,
    ) -> Result<(), HostControlError> {
        state.ready = false;
        state.removal = Some(self.clone());
        state.save(store)
    }

    pub(super) fn validate(&self, state: &RuntimeInstallation) -> Result<(), HostControlError> {
        if self.preview.name != state.name
            || self.preview.runtime_id != state.connection.runtime_id
            || self.completed_environments > self.preview.environments.len()
            || (self.stage == RemovalStage::Retained
                && (!self.preview.retain_state || self.retained_snapshot.is_none()))
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        for environment in &self.preview.environments {
            environment
                .request
                .validate()
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
            if environment.request.runtime_id != self.preview.runtime_id {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        Ok(())
    }
}

fn unavailable() -> HostControlError {
    HostControlError::backend_rejected("installation removal inventory is unavailable")
}

fn installation(
    store: &OperationsStore,
    name: &Id,
) -> Result<RuntimeInstallation, HostControlError> {
    load(store, name)?.ok_or_else(|| {
        HostControlError::invalid("runtime installation is not registered on this machine")
    })
}

fn deployment(state: &RuntimeInstallation) -> Result<&Deployment, HostControlError> {
    state.deployment.as_ref().ok_or_else(|| {
        HostControlError::backend_rejected(
            "resume incomplete setup before removing this installation",
        )
    })
}

fn admin(
    administration: &KubernetesControllerAdministration,
    one_shot: bool,
    request: ControllerAdminRequest<KubernetesResourceSet>,
) -> Result<ControllerAdminResponse<KubernetesResourceSet>, HostControlError> {
    if one_shot {
        administration.controller_admin_once(&request)
    } else {
        administration.controller_admin(&request)
    }
}

fn environment_selection(
    runtime: &Id,
    retain_state: bool,
    project: &Id,
    environment: &Id,
    session: EnvironmentInstanceId,
    response: ControllerAdminResponse<KubernetesResourceSet>,
) -> Result<EnvironmentRemoval, HostControlError> {
    let mut request = RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
        operation: if retain_state {
            RuntimeControllerOperation::StopEnvironment
        } else {
            RuntimeControllerOperation::DeleteEnvironment
        },
        runtime_id: runtime.clone(),
        project_id: Some(project.clone()),
        environment_id: environment.clone(),
        profile_generation: None,
        expected_environment_generation: None,
        creation_idempotency_key: None,
        idempotency_key: unique_id("runtime-remove")?,
        retain_state: Some(retain_state),
    };
    let mut resources = match response {
        ControllerAdminResponse::RemovalPreview {
            environment: selected,
            preview,
        } => {
            let capability = selected.environment;
            if capability.runtime_id != *runtime
                || capability.project_id != *project
                || capability.environment_id != *environment
                || selected.environment_instance != session
                || (!retain_state && !capability.delete_supported)
                || preview.selected_candidates().count() != preview.candidates.len()
            {
                return Err(HostControlError::destructive_refused());
            }
            request.profile_generation = Some(capability.profile_generation);
            request.expected_environment_generation = Some(capability.environment_generation);
            preview
                .candidates
                .into_iter()
                .map(|candidate| candidate.ownership)
                .collect()
        }
        ControllerAdminResponse::UnfinishedRemovalPreview {
            environment: selected,
            resources,
        } => {
            if retain_state {
                return Err(HostControlError::backend_rejected(
                    "unfinished environment creation must be resolved before state can be retained",
                ));
            }
            let launch = selected.launch;
            launch.validate()?;
            if launch.runtime_id != *runtime
                || launch.project_id != *project
                || launch.environment_id.as_ref() != Some(environment)
                || selected.environment_instance != session
            {
                return Err(HostControlError::destructive_refused());
            }
            request.creation_idempotency_key = Some(launch.creation_idempotency_key);
            if let Some(original) = selected.removal {
                if original.operation != request.operation
                    || original.runtime_id != request.runtime_id
                    || original.project_id != request.project_id
                    || original.environment_id != request.environment_id
                    || original.creation_idempotency_key != request.creation_idempotency_key
                {
                    return Err(HostControlError::provider_contract_mismatch());
                }
                request = original;
            }
            resources
        }
        _ => return Err(unavailable()),
    };
    if resources.iter().any(|proof| proof.owner_id != *project) {
        return Err(HostControlError::destructive_refused());
    }
    resources.sort_by(|left, right| left.resource_id.cmp(&right.resource_id));
    request
        .validate()
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    Ok(EnvironmentRemoval {
        session,
        request,
        resources,
    })
}

fn snapshot(
    state: &RuntimeInstallation,
    client: &KubernetesClient,
    administration: &KubernetesControllerAdministration,
    retain_state: bool,
    one_shot: bool,
) -> Result<RuntimeRemovalPreview, HostControlError> {
    let deployment = deployment(state)?;
    let ControllerAdminResponse::Inventory {
        projects,
        environments,
        unfinished_environment,
    } = admin(administration, one_shot, ControllerAdminRequest::Inventory)?
    else {
        return Err(unavailable());
    };
    let mut selected = environments
        .into_iter()
        .map(|entry| {
            (
                entry.environment.project_id,
                entry.environment.environment_id,
                entry.environment_instance,
            )
        })
        .collect::<Vec<_>>();
    if let Some(entry) = unfinished_environment {
        selected.push((
            entry.launch.project_id,
            entry.launch.environment_id.ok_or_else(unavailable)?,
            entry.environment_instance,
        ));
    }
    selected.sort();
    let mut environments = Vec::new();
    for (project, environment, session) in selected {
        let response = admin(
            administration,
            one_shot,
            ControllerAdminRequest::PreviewRemoval {
                operation: DestructiveOperation::Remove,
                project_id: project.clone(),
                environment_id: environment.clone(),
                components: vec![
                    DurabilityScope::Compute,
                    DurabilityScope::Workspace,
                    DurabilityScope::CodexSession,
                    DurabilityScope::Engine,
                ],
            },
        )?;
        environments.push(environment_selection(
            &deployment.runtime_id,
            retain_state,
            &project,
            &environment,
            session,
            response,
        )?);
    }
    // An unfinished creation holds the existing Controller reservation. Resolve
    // it first, using its original key, before processing completed environments.
    environments.sort_by_key(|entry| entry.request.creation_idempotency_key.is_none());
    let mut projects = projects
        .into_iter()
        .map(|project| project.project_id)
        .collect::<Vec<_>>();
    projects.sort();
    Ok(RuntimeRemovalPreview {
        name: state.name.clone(),
        runtime_id: deployment.runtime_id.clone(),
        retain_state,
        projects,
        environments,
        namespaces: vec![
            deployment.system_namespace.clone(),
            deployment.workload_namespace.clone(),
            deployment.network_engine.namespace.clone(),
        ],
        installation: client.installation_removal_targets(deployment)?,
        nodes: client.node_removal_targets(deployment)?,
    })
}

fn same_selection(left: &RuntimeRemovalPreview, right: &RuntimeRemovalPreview) -> bool {
    let mut left = left.clone();
    let mut right = right.clone();
    // Reading a new preview creates no invocation. Ignore only fresh request
    // keys; all selected generations, resource UIDs and retained data must match.
    for preview in [&mut left, &mut right] {
        for environment in &mut preview.environments {
            environment.request.idempotency_key = Id::new("preview").expect("fixed Id");
        }
    }
    left == right
}

fn select_mode(
    mut preview: RuntimeRemovalPreview,
    retain_state: bool,
) -> Result<RuntimeRemovalPreview, HostControlError> {
    preview.retain_state = retain_state;
    for environment in &mut preview.environments {
        environment.request.operation = if retain_state {
            RuntimeControllerOperation::StopEnvironment
        } else {
            RuntimeControllerOperation::DeleteEnvironment
        };
        environment.request.retain_state = Some(retain_state);
        environment.request.idempotency_key = unique_id("runtime-remove")?;
        environment
            .request
            .validate()
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
    }
    Ok(preview)
}

/// Read-only, including after a partially completed removal. A fully retained
/// installation can show its last stopped snapshot without starting a writer;
/// applying it always rechecks the live selection with admission closed.
pub fn preview_removal(
    store: &OperationsStore,
    name: &Id,
    retain_state: bool,
) -> Result<RuntimeRemovalPreview, HostControlError> {
    let state = installation(store, name)?;
    if let Some(progress) = &state.removal
        && !matches!(
            progress.stage,
            RemovalStage::ClosingAdmission | RemovalStage::Retained
        )
    {
        if progress.preview.retain_state != retain_state {
            return Err(HostControlError::backend_rejected(
                "resume the original removal mode before selecting another",
            ));
        }
        return Ok(progress.preview.clone());
    }
    let deployment = deployment(&state)?;
    let client = KubernetesClient::connect(&state.connection)?;
    let administration =
        KubernetesControllerAdministration::connect(&state.connection, deployment.clone())?;
    let one_shot = state
        .removal
        .as_ref()
        .is_some_and(|progress| progress.stage == RemovalStage::ClosingAdmission);
    match snapshot(&state, &client, &administration, retain_state, one_shot) {
        Ok(preview) => Ok(preview),
        Err(error) => match &state.removal {
            Some(progress) if progress.stage == RemovalStage::Retained => select_mode(
                progress.retained_snapshot.clone().ok_or_else(unavailable)?,
                retain_state,
            ),
            Some(progress)
                if progress.stage == RemovalStage::ClosingAdmission
                    && progress.preview.retain_state == retain_state =>
            {
                Ok(progress.preview.clone())
            }
            _ => Err(error),
        },
    }
}

fn apply_environment(
    administration: &KubernetesControllerAdministration,
    selected: &EnvironmentRemoval,
) -> Result<(), HostControlError> {
    let response =
        administration.controller_request_once(&RuntimeControllerControlRequest::Runtime {
            request: Box::new(RuntimeControllerRemoteRequest::Retained(
                selected.request.clone(),
            )),
        })?;
    let RuntimeControllerControlResponse::Runtime { receipt } = response else {
        return Err(unavailable());
    };
    let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
        return Err(HostControlError::provider_contract_mismatch());
    };
    receipt.validate_for_request(&selected.request)?;
    let expected = if selected.request.retain_state == Some(true) {
        RuntimeControllerOutcome::StoppedRetained
    } else {
        RuntimeControllerOutcome::Deleted
    };
    if receipt.outcome != expected {
        return Err(HostControlError::backend_rejected(
            "environment removal is incomplete; resume with its original request",
        ));
    }
    Ok(())
}

/// Apply exactly the confirmed preview. Original lifecycle request keys are
/// persisted before effects, including when a reply is lost or cleanup stops.
/// A progress error preserves that stage for retry, including native cleanup at
/// `Complete` before the installation and project bindings are forgotten.
pub fn remove(
    store: &OperationsStore,
    preview: &RuntimeRemovalPreview,
    mut progress: impl FnMut(RemovalStage) -> Result<(), HostControlError>,
) -> Result<(), HostControlError> {
    let _guard = store.wait_for_environment_set()?;
    let mut state = installation(store, &preview.name)?;
    let deployment = deployment(&state)?.clone();
    if preview.runtime_id != deployment.runtime_id {
        return Err(HostControlError::destructive_refused());
    }
    let mut removal = match &state.removal {
        Some(saved)
            if !matches!(
                saved.stage,
                RemovalStage::ClosingAdmission | RemovalStage::Retained
            ) =>
        {
            if saved.preview != *preview {
                return Err(HostControlError::destructive_refused());
            }
            saved.clone()
        }
        _ => RemovalProgress {
            preview: preview.clone(),
            stage: RemovalStage::ClosingAdmission,
            completed_environments: 0,
            retained_snapshot: None,
        },
    };
    removal.save(&mut state, store)?;
    let operation_id = unique_id("uninstall")?;
    let mut journal = store.open_runtime_journal(&state.name)?;
    journal.append(
        current_timestamp(),
        JournalEvent::Intent {
            operation_id: operation_id.clone(),
            idempotency_key: operation_id.clone(),
            intent_digest: Digest::of_json(
                &serde_json::to_value(&removal)
                    .map_err(|_| HostControlError::provider_contract_mismatch())?,
            )
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
        },
    )?;
    let client = KubernetesClient::connect(&state.connection)?;
    let result = (|| {
        loop {
            progress(removal.stage)?;
            match removal.stage {
                RemovalStage::ClosingAdmission => {
                    client.set_installation_removing(&deployment, true)?;
                    client.start_controller_maintenance(&deployment)?;
                    let administration = KubernetesControllerAdministration::connect(
                        &state.connection,
                        deployment.clone(),
                    )?;
                    let current =
                        snapshot(&state, &client, &administration, preview.retain_state, true)?;
                    if !same_selection(preview, &current) {
                        return Err(HostControlError::backend_rejected(
                            "installation selection changed; review a new removal preview",
                        ));
                    }
                    removal.stage = RemovalStage::Environments;
                }
                RemovalStage::Environments => {
                    client.start_controller_maintenance(&deployment)?;
                    let administration = KubernetesControllerAdministration::connect(
                        &state.connection,
                        deployment.clone(),
                    )?;
                    while let Some(selected) = removal
                        .preview
                        .environments
                        .get(removal.completed_environments)
                    {
                        apply_environment(&administration, selected)?;
                        removal.completed_environments += 1;
                        removal.save(&mut state, store)?;
                    }
                    let ControllerAdminResponse::Inventory {
                        environments,
                        unfinished_environment,
                        ..
                    } = administration.controller_admin_once(&ControllerAdminRequest::Inventory)?
                    else {
                        return Err(unavailable());
                    };
                    if unfinished_environment.is_some()
                        || (!preview.retain_state && !environments.is_empty())
                        || environments.iter().any(|entry| entry.environment.running)
                    {
                        return Err(HostControlError::partial_state());
                    }
                    if preview.retain_state {
                        removal.retained_snapshot =
                            Some(snapshot(&state, &client, &administration, true, true)?);
                    }
                    removal.stage = RemovalStage::SystemServices;
                }
                RemovalStage::SystemServices => {
                    client.stop_hub(&deployment)?;
                    client.stop_controller(&deployment)?;
                    if preview.retain_state {
                        client.stop_node_engine(&deployment, &preview.nodes.engine_uid)?;
                        client.set_installation_removing(&deployment, false)?;
                        removal.stage = RemovalStage::Retained;
                    } else {
                        removal.stage = RemovalStage::Claims;
                    }
                }
                RemovalStage::Claims => {
                    client.remove_installation_claims(&deployment, &preview.installation)?;
                    removal.stage = RemovalStage::NodeFiles;
                }
                RemovalStage::NodeFiles => {
                    client.remove_node_files(&deployment, &preview.nodes)?;
                    removal.stage = RemovalStage::Engine;
                }
                RemovalStage::Engine => {
                    client.stop_node_engine(&deployment, &preview.nodes.engine_uid)?;
                    removal.stage = RemovalStage::Namespaces;
                }
                RemovalStage::Namespaces => {
                    client.remove_installation_namespaces(&deployment, &preview.installation)?;
                    removal.stage = RemovalStage::StorageConfiguration;
                }
                RemovalStage::StorageConfiguration => {
                    client.retire_storage_configuration(&deployment)?;
                    removal.stage = RemovalStage::Complete;
                }
                RemovalStage::Complete | RemovalStage::Retained => {
                    return Ok::<_, HostControlError>(());
                }
            }
            removal.save(&mut state, store)?;
        }
    })();
    journal.append(
        current_timestamp(),
        JournalEvent::ProviderObserved {
            operation_id: operation_id.clone(),
            disposition: if result.is_ok() {
                ProviderDisposition::Succeeded
            } else {
                ProviderDisposition::Partial
            },
            receipt_digest: None,
        },
    )?;
    journal.append(
        current_timestamp(),
        JournalEvent::Terminal {
            operation_id,
            disposition: if result.is_ok() {
                TerminalDisposition::Succeeded
            } else {
                TerminalDisposition::Partial
            },
        },
    )?;
    result?;
    if removal.stage == RemovalStage::Complete {
        store.forget_runtime(
            &NamedRuntime {
                name: state.name.clone(),
                runtime_id: deployment.runtime_id.clone(),
                target: KubernetesTarget::new(&deployment, Some(state.connection.clone()))?,
            },
            &state,
        )?;
    }
    Ok(())
}
