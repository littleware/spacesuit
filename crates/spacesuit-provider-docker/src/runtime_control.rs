use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{
        OperationJournal, Provider, ProviderFailure, ProviderRequest, ProviderResponse,
        ProviderStatus, invoke_recorded_effect,
    },
    configuration::Digest,
    environment::EnvironmentInstanceId,
    host_control::{
        HostControlError, Id, Journal, JournalEvent, JournalRecord, require_exact_ownership,
        require_same_ownership_lineage,
    },
    network_control::PrivateControlIngress,
    runtime_control::{
        AbortPublicationRequest, BeginPublicationRequest, CommitPublicationRequest,
        CreateRuntimeRequest, DeleteClaim, DeleteClaimFence, DeleteHostResult, FreshClaim,
        FreshClaimFence, FreshHostRegistration, FreshReceipt, PreparedProjectInputCleanup,
        ProjectStatus, ProjectStatusRequest, ProjectUnregistrationReceipt, PublicationChunk,
        PublicationReceipt, RUNTIME_CONTROLLER_CONTRACT_VERSION, RegisteredEnvironmentProfile,
        RuntimeBackend, RuntimeBackendFailure, RuntimeController,
        RuntimeControllerCapabilitySnapshot, RuntimeControllerControlFailure,
        RuntimeControllerError, RuntimeControllerErrorCode, RuntimeControllerOperation,
        RuntimeControllerQuota, RuntimeControllerReceipt, RuntimeControllerRemoteReceipt,
        RuntimeControllerRemoteRequest, RuntimeControllerRequest, RuntimeDeleteExecution,
        RuntimeEnvironmentObservation, RuntimeEnvironmentRecord, RuntimeLaunchCheckpoint,
        RuntimeLaunchDisposition, RuntimeLaunchExecution, RuntimeLaunchReason,
        RuntimeLaunchReceipt, RuntimeLaunchRequest, RuntimeLaunchRetryRequest, RuntimeLaunchStage,
        RuntimeMaintenance, RuntimeOperationRequest, RuntimeRetainedExecution,
        UnregisterProjectRequest,
    },
    workspace::WorkspacePlan,
};

use crate::{
    AppServerProcess, AppServerRequest, CodexRuntimeIdentity, DockerCleanupReceipt,
    DockerCleanupScope, DockerDesktopSshEndpoint, DockerDesktopSshReady, DockerFoundationProvider,
    DockerFoundationRequest, DockerFoundationResponse, DockerResourceSet, DockerTarget,
    RemoveWorkspaceRequest, provider::normalize_ed25519_public_key,
};

/// Restored launch input, ready for the shared workspace/service lifecycle.
/// Construction reads only retained publication objects and configures provider
/// credential memory. Engine availability and source resolution still require
/// recorded provider operations before an InputsReady checkpoint is committed.
pub struct DockerRuntimeLaunchPreparation {
    pub definition: spacesuit_core::runtime_control::PreparedProjectDefinition,
    pub plan: spacesuit_core::configuration::ResolvedPlan,
    pub request: crate::EnsureWorkspaceRequest,
    pub content: crate::DockerLaunchContent,
    pub authentication: Option<spacesuit_core::projections::AuthenticationSnapshot>,
}

impl std::fmt::Debug for DockerRuntimeLaunchPreparation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DockerRuntimeLaunchPreparation([PRIVATE])")
    }
}

impl DockerFoundationProvider {
    /// Full removal of a joined, unfinished launch. Reuse normal cleanup when
    /// its resource checkpoint exists; the same intent also covers earlier
    /// partial Docker creation and the input probe.
    pub fn remove_cancelled_runtime_launch(
        &mut self,
        execution: &RuntimeLaunchExecution,
        retained: Option<&DockerRuntimeLaunchCheckpoint>,
        journal: &mut impl OperationJournal,
        clock: &mut impl FnMut() -> String,
    ) -> Result<RuntimeLaunchDisposition, RuntimeLaunchReason> {
        if !execution.removal_requested || !execution.receipt.cancellation_requested {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        if let Some(checkpoint) = retained {
            checkpoint.validate_for(execution, self.target())?;
        }
        let operation = execution
            .effect_id("remove-incomplete")
            .map_err(runtime_launch_effect_error)?;
        if let Some(resources) = retained.and_then(DockerRuntimeLaunchCheckpoint::resources) {
            self.remove_runtime_environment(
                resources,
                None,
                &execution.receipt.operation_id,
                &operation,
                journal,
                clock,
            )
            .map_err(runtime_launch_effect_error)?;
        }
        let intent = Digest::of_json(&serde_json::json!({
            "kind": "remove-incomplete", "environment": execution.receipt.environment_id,
            "project": execution.request.project_id, "target": self.target().fingerprint(),
            "creation": execution.prior_environment.as_ref().map_or(&execution.receipt.operation_id,
                |prior| &prior.ownership.creation_nonce),
        }))
        .map_err(|_| RuntimeLaunchReason::OwnershipMismatch)?;
        invoke_recorded_effect(
            journal,
            ProviderRequest {
                operation_id: operation.clone(),
                idempotency_key: Id::new(format!("{operation}-key"))
                    .map_err(runtime_launch_effect_error)?,
                intent_digest: intent.clone(),
                payload: (),
            },
            clock,
            || {
                self.remove_incomplete_runtime_launch(execution)?;
                Ok(((), intent))
            },
        )
        .map_err(runtime_launch_effect_error)?;
        Ok(RuntimeLaunchDisposition::Absent)
    }

    /// Cancellation never launches, restores, stops or deletes a workspace.
    /// Read the exact retained handles and possible creation resources after
    /// the launch worker has stopped; failed inspection is not absence.
    pub fn observe_runtime_launch_cancellation(
        &mut self,
        execution: &RuntimeLaunchExecution,
        retained: Option<&DockerRuntimeLaunchCheckpoint>,
    ) -> RuntimeLaunchDisposition {
        use RuntimeLaunchDisposition::{Absent, Retained, Uncertain};
        let mut inspect = || -> Result<RuntimeLaunchDisposition, RuntimeLaunchReason> {
            if !execution.receipt.cancellation_requested {
                return Err(RuntimeLaunchReason::OperationConflict);
            }
            if let Some(checkpoint) = retained {
                checkpoint.validate_for(execution, self.target())?;
            } else if execution.checkpoint.is_some() {
                return Err(RuntimeLaunchReason::OwnershipMismatch);
            }
            let resources = retained.and_then(DockerRuntimeLaunchCheckpoint::resources);
            if let Some(resources) = resources {
                self.observe_cleanup_resources(resources)
                    .map_err(|_| RuntimeLaunchReason::Uncertain)?;
            }
            let absent = self
                .cancelled_launch_resources_absent(execution)
                .map_err(|_| RuntimeLaunchReason::Uncertain)?;
            if absent {
                if let Some(resources) = resources
                    && !self
                        .primary_container_absent(resources)
                        .map_err(|_| RuntimeLaunchReason::Uncertain)?
                {
                    return Ok(Uncertain);
                }
                return Ok(Absent);
            }
            // A partial creation or backend/core write gap has not established
            // the full resource checkpoint. Keep it for exact reconciliation.
            Ok(
                if resources
                    .is_some_and(|resources| self.cancelled_launch_resources_retained(resources))
                    && execution.checkpoint.as_ref().is_some_and(|checkpoint| {
                        matches!(
                            checkpoint.stage,
                            RuntimeLaunchStage::ResourcesReady | RuntimeLaunchStage::ServicesReady
                        )
                    })
                {
                    Retained
                } else {
                    Uncertain
                },
            )
        };
        inspect().unwrap_or(Uncertain)
    }

    pub fn prepare_runtime_launch(
        &mut self,
        execution: &RuntimeLaunchExecution,
        discovery: &crate::DockerDiscovery,
        retained: Option<&DockerRuntimeLaunchCheckpoint>,
        prior: Option<&DockerRuntimeLaunchPrior>,
        now: jiff::Timestamp,
    ) -> Result<DockerRuntimeLaunchPreparation, RuntimeLaunchReason> {
        use RuntimeLaunchReason::*;
        use spacesuit_core::{
            environment::prepare_environment_instance, projections::PreparedProjectionSet,
        };
        if now.as_millisecond() < 0 || now.as_millisecond() as u64 >= execution.deadline_ms {
            return Err(RuntimeUnavailable);
        }
        if discovery.target != *self.target() {
            return Err(OwnershipMismatch);
        }
        if let Some(retained) = retained {
            retained.validate_for(execution, self.target())?;
        }
        match (&execution.prior_environment, prior) {
            (None, None) => {}
            (Some(recorded), Some(prior))
                if prior.environment.resources.container_ownership == recorded.ownership
                    && prior.environment.environment_generation
                        == recorded.environment_generation
                    && prior.environment.resources.environment_id
                        == execution.receipt.environment_id
                    && prior.environment.resources.environment_instance_id
                        == execution.environment_instance_id
                    && prior.environment.resources.target_fingerprint
                        == *self.target().fingerprint() => {}
            _ => return Err(OwnershipMismatch),
        }
        let definition = execution
            .inputs
            .load_definition()
            .map_err(|_| InputUnavailable)?;
        if definition.runtime_id != execution.request.runtime_id
            || definition.project_id != execution.request.project_id
            || (definition.maintenance.is_some()
                && definition.maintenance
                    != execution
                        .request
                        .reconfigure
                        .as_ref()
                        .and_then(|target| target.maintenance))
        {
            return Err(OwnershipMismatch);
        }
        let configuration = definition
            .configuration
            .clone()
            .into_document()
            .map_err(|_| InputUnavailable)?;
        if spacesuit_core::runtime_control::runtime_inputs_require_native_owner(
            &configuration,
            &definition.live_bindings,
        ) {
            return Err(HostDependent);
        }
        let observed_at = now.to_string();
        let valid_until = (now + jiff::SignedDuration::from_mins(5)).to_string();
        let backend =
            crate::backend_observations(&configuration, discovery, &observed_at, &valid_until)
                .map_err(|_| HostDependent)?;
        let plan = crate::compile_launch_plan(
            &configuration,
            &backend,
            &definition.git_context_resolutions,
            &observed_at,
        )
        .map_err(|_| InputUnavailable)?;
        let mut inputs = execution
            .inputs
            .load_inputs(&plan)
            .map_err(|_| InputUnavailable)?;
        let workspace = crate::prepare_launch_workspace(
            &configuration,
            &plan,
            execution.request.source_ref.as_ref(),
        )
        .map_err(|_| InputUnavailable)?;
        let environment =
            prepare_environment_instance(&configuration, &plan, &execution.environment_instance_id)
                .map_err(|_| InputUnavailable)?;
        if environment.environment_id() != execution.receipt.environment_id.as_str() {
            return Err(OwnershipMismatch);
        }
        let source_digest = crate::projection_sources_digest(&configuration, &inputs.projections)
            .map_err(|_| InputUnavailable)?;
        if !execution
            .request
            .reconfigure
            .as_ref()
            .is_some_and(|target| target.maintenance_only())
        {
            crate::configure_workspace_credentials(
                self,
                &workspace,
                &mut inputs.projections,
                Default::default(),
            )
            .map_err(|_| CredentialUnavailable)?;
        }
        let PreparedProjectionSet {
            mounts,
            environment: environment_values,
            files,
            context_injection,
            managed_codex_requirements,
            ..
        } = inputs.projections;
        let image = crate::ContainerImage::new(definition.image_identity.as_str())
            .map_err(|_| ImageUnavailable)?;
        if retained.is_some_and(|checkpoint| {
            checkpoint.image_identity != image.digest()
                || checkpoint.workspace.workspace_id() != workspace.workspace_id()
        }) {
            return Err(OwnershipMismatch);
        }
        let mut request = crate::EnsureWorkspaceRequest::new(
            definition.project_id.clone(),
            execution.receipt.environment_id.clone(),
            execution.receipt.operation_id.clone(),
            image,
            environment.runtime_user(),
            workspace,
        )
        .map_err(|_| InputUnavailable)?
        .with_projections(mounts, environment_values)
        .map_err(|_| InputUnavailable)?;
        let ingress = execution
            .request
            .session_public_key
            .as_ref()
            .map(|_| PrivateControlIngress::radio_hub_ssh())
            .transpose()
            .map_err(|_| InputUnavailable)?;
        request = crate::configure_launch_workspace(
            request,
            &configuration,
            &environment,
            self.target(),
            crate::configured_runtime_security(&configuration, self.target())
                .map_err(|_| HostDependent)?,
            crate::configured_private_engine_plan(&configuration).map_err(|_| HostDependent)?,
            ingress,
        )
        .map_err(|_| HostDependent)?;
        if let Some(resources) = retained.and_then(DockerRuntimeLaunchCheckpoint::resources) {
            request = request.with_prior_resources(resources.clone());
        } else if let Some(prior) = prior {
            request = request.with_prior_resources(prior.environment.resources.clone());
            if execution
                .request
                .reconfigure
                .as_ref()
                .is_some_and(|target| target.force_recreate)
            {
                request = request.with_prior_replaceable_compute_ownership(
                    prior.environment.resources.container_ownership.clone(),
                );
            }
        }
        Ok(DockerRuntimeLaunchPreparation {
            definition,
            plan,
            request,
            content: crate::DockerLaunchContent {
                configuration_digest: configuration.configuration_digest().clone(),
                source_digest,
                files,
                context: context_injection,
                requirements: managed_codex_requirements,
            },
            authentication: inputs.authentication,
        })
    }

    /// Execute the shared creation phase on the lifecycle worker. The caller
    /// acknowledges checkpoints only after the owner has committed them. This
    /// function holds no store handle and never reports session readiness.
    pub fn realize_runtime_workspace(
        &mut self,
        execution: &RuntimeLaunchExecution,
        retained: Option<DockerRuntimeLaunchCheckpoint>,
        prior: Option<DockerRuntimeLaunchPrior>,
        journal: &mut impl OperationJournal,
        mut commit: impl FnMut(DockerRuntimeLaunchCheckpoint) -> Result<(), RuntimeLaunchReason>,
        clock: &mut impl FnMut() -> jiff::Timestamp,
    ) -> Result<
        (
            Option<spacesuit_core::projections::AuthenticationSnapshot>,
            DockerRuntimeLaunchCheckpoint,
        ),
        RuntimeLaunchReason,
    > {
        use spacesuit_core::{
            host_control::HostControlErrorCode, runtime_control::ProjectUnavailableReason,
        };
        let started = clock().as_millisecond();
        if started < 0 || started as u64 >= execution.deadline_ms {
            return Err(RuntimeLaunchReason::RuntimeUnavailable);
        }
        // Discovery is read-only and must remain possible while an earlier
        // mutating effect awaits ownership inspection after a lost reply.
        let discovery_request = ProviderRequest {
            operation_id: execution
                .effect_id("discover")
                .map_err(runtime_launch_effect_error)?,
            idempotency_key: execution
                .effect_id("discover-key")
                .map_err(runtime_launch_effect_error)?,
            intent_digest: self.target().fingerprint().clone(),
            payload: DockerFoundationRequest::Discover,
        };
        let discovery_operation = discovery_request.operation_id.clone();
        let discovery_key = discovery_request.idempotency_key.clone();
        let response = Provider::invoke(self, discovery_request)
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        if response.operation_id != discovery_operation || response.idempotency_key != discovery_key
        {
            return Err(RuntimeLaunchReason::OwnershipMismatch);
        }
        let response =
            crate::accept_foundation_response(response).map_err(runtime_launch_effect_error)?;
        let DockerFoundationResponse::Discovery(discovery) = response.payload else {
            return Err(RuntimeLaunchReason::OwnershipMismatch);
        };
        let prepared = self.prepare_runtime_launch(
            execution,
            &discovery,
            retained.as_ref(),
            prior.as_ref(),
            clock(),
        )?;
        if execution
            .request
            .reconfigure
            .as_ref()
            .is_some_and(|target| target.maintenance_only())
        {
            let prior = prior.ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
            let resources = &prior.environment.resources;
            if !prior.environment.removed_resource_ids.is_empty()
                || prepared.plan.fingerprint() != &prior.plan_fingerprint
                || prepared.request.image != resources.image
            {
                return Err(RuntimeLaunchReason::OperationConflict);
            }
            let refresh_authentication =
                execution
                    .request
                    .reconfigure
                    .as_ref()
                    .is_some_and(|target| {
                        target.maintenance == Some(RuntimeMaintenance::RefreshAuthentication)
                    });
            let sync_generated = execution
                .request
                .reconfigure
                .as_ref()
                .is_some_and(|target| {
                    target.maintenance == Some(RuntimeMaintenance::SyncGenerated)
                });
            if (refresh_authentication || sync_generated) && !resources.running {
                return Err(RuntimeLaunchReason::OperationConflict);
            }
            if refresh_authentication && resources.has_live_codex_authentication() {
                let target = format!("/home/{}/.codex/auth.json", resources.runtime_user);
                let binding = prepared
                    .request
                    .projection_mounts
                    .iter()
                    .find(|binding| binding.target_path() == target)
                    .ok_or(RuntimeLaunchReason::CredentialUnavailable)?;
                if !self
                    .live_codex_authentication_binding_matches(resources, binding)
                    .map_err(|_| RuntimeLaunchReason::CredentialUnavailable)?
                {
                    return Err(RuntimeLaunchReason::CredentialUnavailable);
                }
            } else if refresh_authentication && prepared.authentication.is_none() {
                return Err(RuntimeLaunchReason::CredentialUnavailable);
            }
            let mut checkpoint = if let Some(checkpoint) = retained {
                checkpoint
            } else {
                let mut checkpoint = DockerRuntimeLaunchCheckpoint::inputs(
                    execution,
                    prior.plan_fingerprint.clone(),
                    resources.image.digest(),
                    prior.workspace.clone(),
                );
                checkpoint.source_digest = prior.source_digest.clone();
                checkpoint.files = prior.files.clone();
                if sync_generated {
                    for file in &prepared.content.files {
                        checkpoint
                            .files
                            .retain(|prior| prior.target_path != file.target_path());
                        checkpoint
                            .files
                            .push(crate::DockerProjectionFileRecord::from(file));
                    }
                    checkpoint
                        .files
                        .sort_by(|left, right| left.target_path.cmp(&right.target_path));
                }
                checkpoint.authentication_source_version = if refresh_authentication {
                    prepared
                        .authentication
                        .as_ref()
                        .map(|snapshot| snapshot.source_version().as_str().to_owned())
                } else {
                    prior.authentication_source_version.clone()
                };
                checkpoint.prior = Some(Box::new(prior.clone()));
                commit(checkpoint.clone())?;
                checkpoint
            };
            let mut observed = resources.clone();
            if !refresh_authentication && !sync_generated {
                observed = crate::lifecycle::resume_launch_workspace(
                    self,
                    journal,
                    resources,
                    &mut |step, _| execution.effect_id(step),
                    &mut || clock().to_string(),
                )
                .map_err(runtime_launch_effect_error)?;
            }
            if checkpoint.resources.as_ref() != Some(&observed) {
                checkpoint = checkpoint.with_resources(observed);
                commit(checkpoint.clone())?;
            }
            if sync_generated && checkpoint.maintenance_result.is_none() {
                let generated: BTreeSet<_> = prepared
                    .definition
                    .projections
                    .iter()
                    .filter(|projection| {
                        projection.mechanism
                            == spacesuit_core::projections::ProjectionTargetMechanism::Generate
                    })
                    .map(|projection| projection.projection_id.clone())
                    .collect();
                let files = prepared
                    .content
                    .files
                    .into_iter()
                    .filter(|file| generated.contains(file.projection_id()))
                    .collect();
                let receipts = self
                    .synchronize_generated_projections(
                        journal,
                        resources,
                        &prior.plan_fingerprint,
                        files,
                        &mut |step, _| execution.effect_id(step),
                        &mut || clock().to_string(),
                    )
                    .map_err(runtime_launch_effect_error)?;
                checkpoint.maintenance_result =
                    Some(DockerRuntimeMaintenanceResult::SyncGenerated(receipts));
                commit(checkpoint.clone())?;
            }
            return Ok((
                if refresh_authentication {
                    prepared.authentication
                } else {
                    None
                },
                checkpoint,
            ));
        }
        if let Some(checkpoint) = &retained {
            self.retain_workspace_checkpoint(checkpoint.workspace.clone());
        }
        let mut operation_identity = |step: &str, _sequence: usize| execution.effect_id(step);
        let mut timestamp = || clock().to_string();
        let mut checkpoint = if let Some(checkpoint) = retained {
            checkpoint
        } else {
            let operation = execution
                .effect_id("check-inputs")
                .map_err(runtime_launch_effect_error)?;
            let input_request = ProviderRequest {
                operation_id: operation.clone(),
                idempotency_key: execution
                    .effect_id("check-inputs-key")
                    .map_err(runtime_launch_effect_error)?,
                intent_digest: Digest::of_json(&serde_json::json!(prepared.definition))
                    .map_err(|_| RuntimeLaunchReason::InputUnavailable)?,
                payload: (),
            };
            let mut unavailable = None;
            if !crate::lifecycle::completed_launch_effect(
                journal,
                &input_request,
                &prepared.definition.image_identity,
                &mut timestamp,
            )
            .map_err(runtime_launch_effect_error)?
            {
                invoke_recorded_effect(journal, input_request, &mut timestamp, || {
                    match self.check_runtime_project_inputs(&prepared.definition, &operation) {
                        Ok(()) => Ok(((), prepared.definition.image_identity.clone())),
                        Err(reason) => {
                            unavailable = Some(match reason {
                                ProjectUnavailableReason::ImageUnavailable => {
                                    RuntimeLaunchReason::ImageUnavailable
                                }
                                ProjectUnavailableReason::HostDependent => {
                                    RuntimeLaunchReason::HostDependent
                                }
                                ProjectUnavailableReason::CredentialUnavailable => {
                                    RuntimeLaunchReason::CredentialUnavailable
                                }
                                _ => RuntimeLaunchReason::InputUnavailable,
                            });
                            Err(ProviderFailure {
                                retryable: true,
                                // Engine loss may leave the exact availability
                                // probe retained; never treat it as proven absence.
                                may_have_mutated: reason
                                    == ProjectUnavailableReason::RuntimeUnavailable,
                            })
                        }
                    }
                })
                .map_err(|error| {
                    if error.code == HostControlErrorCode::PartialState {
                        RuntimeLaunchReason::Uncertain
                    } else {
                        unavailable.unwrap_or_else(|| runtime_launch_effect_error(error))
                    }
                })?;
            }
            let workspace = if let Some(prior) = &prior {
                prior.workspace.clone()
            } else if let Some(plan) = prepared.request.workspace.local_plan() {
                plan.clone()
            } else {
                let source_request = ProviderRequest {
                    operation_id: execution
                        .effect_id("resolve-source")
                        .map_err(runtime_launch_effect_error)?,
                    idempotency_key: execution
                        .effect_id("resolve-source-key")
                        .map_err(runtime_launch_effect_error)?,
                    intent_digest: Digest::of_json(&serde_json::json!({
                        "workspace":prepared.request.workspace,
                        "image":prepared.definition.image_identity,
                    }))
                    .map_err(|_| RuntimeLaunchReason::InputUnavailable)?,
                    payload: prepared.request.clone(),
                };
                let recorded_request = ProviderRequest {
                    operation_id: source_request.operation_id.clone(),
                    idempotency_key: source_request.idempotency_key.clone(),
                    intent_digest: source_request.intent_digest.clone(),
                    payload: (),
                };
                invoke_recorded_effect(journal, recorded_request, &mut timestamp, || {
                    let workspace =
                        self.resolve_workspace_checkpoint(&source_request, None, false)?;
                    let digest = Digest::of_json(&serde_json::json!(workspace)).map_err(|_| {
                        ProviderFailure {
                            retryable: false,
                            may_have_mutated: true,
                        }
                    })?;
                    Ok((workspace, digest))
                })
                .map_err(runtime_launch_effect_error)?
            };
            let mut checkpoint = DockerRuntimeLaunchCheckpoint::inputs(
                execution,
                prepared.plan.fingerprint().clone(),
                prepared.request.image.digest(),
                workspace,
            );
            checkpoint.source_digest = Some(prepared.content.source_digest.clone());
            checkpoint.authentication_source_version = prepared
                .authentication
                .as_ref()
                .map(|snapshot| snapshot.source_version().as_str().to_owned())
                .or_else(|| {
                    prior
                        .as_ref()
                        .and_then(|prior| prior.authentication_source_version.clone())
                });
            checkpoint.files = prepared
                .content
                .files
                .iter()
                .map(crate::DockerProjectionFileRecord::from)
                .collect();
            checkpoint.prior = prior.map(Box::new);
            commit(checkpoint.clone())?;
            checkpoint
        };
        if let Some(preview) = execution
            .request
            .reconfigure
            .as_ref()
            .and_then(|target| target.recreate.as_deref())
        {
            let prior = checkpoint
                .prior
                .as_ref()
                .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
            let mut observations = crate::resource_observations(&prior.environment.resources)
                .map_err(runtime_launch_effect_error)?;
            observations.retain(|resource| {
                !prior
                    .environment
                    .removed_resource_ids
                    .contains(&resource.recorded_ownership.resource_id)
            });
            for resource in &mut observations {
                resource.activity = spacesuit_core::operations::ResourceActivity::Inactive;
            }
            let current = spacesuit_core::operations::DestructivePreview::new(
                spacesuit_core::operations::DestructiveOperation::Recreate,
                preview.scope.clone(),
                Some(prior.plan_fingerprint.clone()),
                preview.selected_scopes.clone(),
                &observations,
            )
            .map_err(runtime_launch_effect_error)?;
            if current != *preview {
                return Err(RuntimeLaunchReason::OwnershipMismatch);
            }
            let operation = execution
                .effect_id("recreate-cleanup")
                .map_err(runtime_launch_effect_error)?;
            let removed = format!("{operation}-remove");
            let completed = journal.records().iter().any(|record| {
                matches!(&record.event, JournalEvent::Terminal { operation_id, disposition }
                    if operation_id.as_str() == removed
                        && *disposition == spacesuit_core::host_control::TerminalDisposition::Succeeded)
            });
            if preview.selected_candidates().next().is_some() && !completed {
                if checkpoint.resources.is_some() {
                    return Err(RuntimeLaunchReason::Uncertain);
                }
                self.remove_runtime_environment(
                    &prior.environment.resources,
                    Some(preview),
                    &preview.destructive_authorization_id,
                    &operation,
                    journal,
                    &mut timestamp,
                )
                .map_err(runtime_launch_effect_error)?;
            }
        }
        self.retain_workspace_checkpoint(checkpoint.workspace.clone());
        let intent_digest = Digest::of_json(&serde_json::json!({
            "kind":"runtime-workspace", "operation":execution.receipt.operation_id,
            "definition":prepared.definition.configuration, "image":prepared.definition.image_identity,
            "workspace":checkpoint.workspace, "target":self.target().fingerprint(),
        })).map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
        let compute = if let Some(resources) = checkpoint.resources() {
            crate::DockerLaunchCompute::Retained(Box::new(resources.clone()))
        } else {
            crate::DockerLaunchCompute::Unrestricted {
                request: Box::new(prepared.request),
                intent_digest,
                workspace_checkpoint: Some(Box::new(checkpoint.workspace.clone())),
            }
        };
        let history = checkpoint
            .prior
            .as_ref()
            .map(|prior| crate::DockerLaunchHistory {
                resources: prior.environment.resources.clone(),
                source_digest: prior.source_digest.clone(),
                codex_runtime: prior.codex_runtime.clone(),
                files: prior.files.clone(),
            });
        crate::realize_launch_workspace::<RuntimeLaunchReason>(
            self,
            journal,
            compute,
            history.as_ref(),
            prepared.content,
            |resources| {
                checkpoint = checkpoint.clone().with_resources(resources.clone());
                commit(checkpoint.clone())
            },
            // The Controller acknowledges the exact stop intent (including
            // the observed process generation) through this operation's journal.
            |_, _, _| Ok(()),
            &mut operation_identity,
            &mut timestamp,
        )?;
        Ok((prepared.authentication, checkpoint))
    }

    /// Finish a newly realized workspace using the shared native service steps.
    /// Readiness requires the registered app-server project and, when selected,
    /// the restricted Hub SSH route. The owner persists it before enrollment.
    pub fn realize_runtime_services(
        &mut self,
        execution: &RuntimeLaunchExecution,
        authentication: Option<spacesuit_core::projections::AuthenticationSnapshot>,
        checkpoint: &DockerRuntimeLaunchCheckpoint,
        mut commit: impl FnMut(DockerRuntimeLaunchCheckpoint) -> Result<(), RuntimeLaunchReason>,
        journal: &mut impl OperationJournal,
        clock: &mut impl FnMut() -> jiff::Timestamp,
    ) -> Result<DockerRuntimeLaunchCheckpoint, RuntimeLaunchReason> {
        checkpoint.validate_for(execution, self.target())?;
        let mut checkpoint = checkpoint.clone();
        let maintenance = execution
            .request
            .reconfigure
            .as_ref()
            .and_then(|target| target.maintenance);
        if maintenance == Some(RuntimeMaintenance::SyncGenerated) {
            let prior = checkpoint
                .prior
                .as_ref()
                .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
            return Ok(checkpoint.clone().with_services(
                prior.environment.readiness.clone(),
                prior
                    .codex_runtime
                    .clone()
                    .ok_or(RuntimeLaunchReason::InputUnavailable)?,
            ));
        }
        let explicit_update = maintenance == Some(RuntimeMaintenance::UpdateCodex);
        let auto_update = execution
            .inputs
            .load_definition()
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?
            .configuration
            .into_document()
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?
            .codex_auto_update_enabled();
        if maintenance != Some(RuntimeMaintenance::RefreshAuthentication)
            && (explicit_update || auto_update)
        {
            self.update_runtime_codex(
                execution,
                &mut checkpoint,
                explicit_update,
                &mut commit,
                journal,
                clock,
            )?;
        }
        let resources = checkpoint
            .resources()
            .ok_or(RuntimeLaunchReason::OperationConflict)?;
        if execution
            .request
            .reconfigure
            .as_ref()
            .is_some_and(|target| {
                target.maintenance == Some(RuntimeMaintenance::RefreshAuthentication)
            })
            && resources.has_live_codex_authentication()
        {
            // The workspace phase checked the exact live binding. No service
            // action is needed to synchronize a live file.
            let prior = checkpoint
                .prior
                .as_ref()
                .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
            let ready = checkpoint.clone().with_services(
                prior.environment.readiness.clone(),
                prior
                    .codex_runtime
                    .clone()
                    .ok_or(RuntimeLaunchReason::InputUnavailable)?,
            );
            ready.validate_for(execution, self.target())?;
            return Ok(ready);
        }
        let mut identity = |step: &str, _sequence: usize| execution.effect_id(step);
        let mut timestamp = || clock().to_string();
        if let Some(authentication) = authentication {
            let previous_source = checkpoint
                .prior
                .as_ref()
                .filter(|_| {
                    !execution
                        .request
                        .reconfigure
                        .as_ref()
                        .is_some_and(|target| {
                            target.maintenance == Some(RuntimeMaintenance::RefreshAuthentication)
                        })
                })
                .filter(|prior| {
                    prior.environment.resources.codex_home_ownership()
                        == resources.codex_home_ownership()
                })
                .and_then(|prior| prior.authentication_source_version.as_deref())
                .map(spacesuit_core::projections::SourceVersion::parse)
                .transpose()
                .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
            let operation = execution
                .effect_id("seed-authentication")
                .map_err(runtime_launch_effect_error)?;
            let source = authentication.source_version().clone();
            let intent = Digest::of_json(&serde_json::json!({
                "resources": resources, "source": source, "previousSource": previous_source,
            }))
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
            let request = ProviderRequest {
                operation_id: operation,
                idempotency_key: execution
                    .effect_id("seed-authentication-key")
                    .map_err(runtime_launch_effect_error)?,
                intent_digest: intent.clone(),
                payload: (),
            };
            if !crate::lifecycle::completed_launch_effect(
                journal,
                &request,
                &intent,
                &mut timestamp,
            )
            .map_err(runtime_launch_effect_error)?
            {
                let preserve = previous_source.as_ref() == Some(authentication.source_version())
                    && self
                        .has_codex_authentication(resources)
                        .map_err(|_| RuntimeLaunchReason::Uncertain)?;
                if checkpoint.prior.is_some()
                    && !preserve
                    && !self
                        .codex_authentication_matches(resources, &authentication)
                        .map_err(|_| RuntimeLaunchReason::Uncertain)?
                {
                    crate::lifecycle::stop_launch_service::<HostControlError>(
                        self,
                        journal,
                        resources,
                        "authentication-stop-app-server",
                        &intent,
                        |_, _| Ok(()),
                        &mut identity,
                        &mut timestamp,
                    )
                    .map_err(runtime_launch_effect_error)?;
                }
                // Explicit refresh compares current bytes; an ordinary launch
                // preserves credentials refreshed inside the retained home.
                let explicit_unchanged =
                    execution
                        .request
                        .reconfigure
                        .as_ref()
                        .is_some_and(|target| {
                            target.maintenance == Some(RuntimeMaintenance::RefreshAuthentication)
                        })
                        && self
                            .codex_authentication_matches(resources, &authentication)
                            .map_err(|_| RuntimeLaunchReason::Uncertain)?;
                if explicit_unchanged {
                    invoke_recorded_effect(journal, request, &mut timestamp, || Ok(((), intent)))
                        .map_err(runtime_launch_effect_error)?;
                } else {
                    self.materialize_runtime_authentication(
                        journal,
                        resources,
                        authentication,
                        previous_source.as_ref(),
                        request,
                        &mut timestamp,
                    )
                    .map_err(runtime_launch_effect_error)?;
                }
            }
        }
        let runtime = crate::inspect_codex_for_launch(self, resources)
            .map_err(runtime_launch_effect_error)?;
        let process = crate::realize_launch_services::<HostControlError>(
            self,
            journal,
            resources,
            &runtime.runtime_digest,
            checkpoint
                .prior
                .as_ref()
                .map(|prior| prior.environment.readiness.app_server_process_generation),
            execution.request.project_id.as_str(),
            || Ok(()),
            &mut identity,
            &mut timestamp,
        )
        .map_err(runtime_launch_effect_error)?;
        let desktop_key = checkpoint.prior.as_ref().and_then(|prior| {
            prior
                .environment
                .readiness
                .desktop_authorized_public_key
                .as_deref()
        });
        let radio_key = execution.request.session_public_key.as_deref();
        let environment_generation = checkpoint.environment_generation()?;
        if radio_key.is_none() && desktop_key.is_none() {
            let ready = checkpoint.clone().with_services(
                DockerEnvironmentReadinessRegistration::for_runtime(&process, None, None)
                    .map_err(runtime_launch_effect_error)?,
                runtime,
            );
            ready.validate_for(execution, self.target())?;
            return Ok(ready);
        }
        let ssh_intent = Digest::of_json(&serde_json::json!({
            "resources": resources, "sessionKey": execution.request.session_public_key,
            "desktopKey": desktop_key, "environmentGeneration": environment_generation,
        }))
        .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
        let ssh = invoke_recorded_effect(
            journal,
            ProviderRequest {
                operation_id: execution
                    .effect_id("prepare-session")
                    .map_err(runtime_launch_effect_error)?,
                idempotency_key: execution
                    .effect_id("prepare-session-key")
                    .map_err(runtime_launch_effect_error)?,
                intent_digest: ssh_intent.clone(),
                payload: (),
            },
            &mut timestamp,
            || {
                let radio_session = radio_key.map(|key| (key.as_bytes(), environment_generation));
                let ssh = if let Some(key) = desktop_key {
                    self.start_environment_ssh(resources, &process, key.as_bytes(), radio_session)?
                } else {
                    self.start_runtime_ssh(resources, &process, radio_session)?
                };
                let receipt = Digest::of_json(&serde_json::json!({
                    "intent": ssh_intent, "hostKey": ssh.host_public_key,
                }))
                .map_err(|_| ProviderFailure {
                    retryable: false,
                    may_have_mutated: true,
                })?;
                Ok((ssh, receipt))
            },
        )
        .map_err(runtime_launch_effect_error)?;
        let readiness = DockerEnvironmentReadinessRegistration::for_authorized_clients(
            &process,
            Some(&ssh),
            desktop_key.map(str::as_bytes),
            radio_key.map(str::as_bytes),
        )
        .map_err(runtime_launch_effect_error)?;
        let ready = checkpoint.clone().with_services(readiness, runtime);
        ready.validate_for(execution, self.target())?;
        Ok(ready)
    }
}

impl DockerFoundationProvider {
    fn update_runtime_codex(
        &mut self,
        execution: &RuntimeLaunchExecution,
        checkpoint: &mut DockerRuntimeLaunchCheckpoint,
        explicit: bool,
        commit: &mut impl FnMut(DockerRuntimeLaunchCheckpoint) -> Result<(), RuntimeLaunchReason>,
        journal: &mut impl OperationJournal,
        clock: &mut impl FnMut() -> jiff::Timestamp,
    ) -> Result<(), RuntimeLaunchReason> {
        use crate::{CodexUpdateDisposition as Disposition, CodexUpdateResult};
        if checkpoint.maintenance_result.is_some() {
            return Ok(());
        }
        let resources = checkpoint
            .resources
            .clone()
            .ok_or(RuntimeLaunchReason::OperationConflict)?;
        let current = crate::inspect_codex_for_launch(self, &resources)
            .map_err(runtime_launch_effect_error)?;
        let retained = |disposition, reason: Option<String>| CodexUpdateResult {
            disposition,
            previous_release: current.release.clone(),
            release: current.release.clone(),
            reason,
        };
        let result = (|| {
            if checkpoint.codex_update.is_none() {
                let latest = match self.latest_codex_release(&resources, current.architecture) {
                    Ok(latest) => latest,
                    Err(error) if !explicit => {
                        return Ok(retained(
                            Disposition::Deferred,
                            Some(error.message().into()),
                        ));
                    }
                    Err(error) => {
                        return Err(runtime_launch_effect_error(error.into_host_control()));
                    }
                };
                match crate::is_codex_release_newer(&latest.release, &current.release) {
                    Some(false) => return Ok(retained(Disposition::Current, None)),
                    None if !explicit => {
                        return Ok(retained(
                            Disposition::Deferred,
                            Some("the active Codex release cannot be compared safely".into()),
                        ));
                    }
                    None => return Err(RuntimeLaunchReason::InputUnavailable),
                    Some(true) => {}
                }
                checkpoint.codex_update = Some(DockerRuntimeCodexUpdate {
                    previous: current.clone(),
                    release: latest,
                });
                // Freeze both identities before downloading or admitting an
                // installation. Recovery must not select a newer release.
                commit(checkpoint.clone())?;
            }
            let update = checkpoint
                .codex_update
                .as_ref()
                .expect("update selected")
                .clone();
            let intent = Digest::of_json(&serde_json::json!({
                "resources": resources, "update": update,
            }))
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
            let request = ProviderRequest {
                operation_id: execution
                    .effect_id("update-codex-runtime")
                    .map_err(runtime_launch_effect_error)?,
                idempotency_key: execution
                    .effect_id("update-codex-runtime-key")
                    .map_err(runtime_launch_effect_error)?,
                intent_digest: intent,
                payload: (),
            };
            let uncertain =
                crate::lifecycle::launch_effect_needs_inspection(journal, &request.operation_id);
            let recovery_stop = execution
                .effect_id("stop-interrupted-update")
                .map_err(runtime_launch_effect_error)?;
            let recovery_started = journal.records().iter().any(|record| {
                matches!(&record.event, JournalEvent::Intent { operation_id, .. }
                    if operation_id == &recovery_stop)
            });
            if uncertain && (current == update.previous || recovery_started) {
                // Never stop active agent work to recover an installer. A
                // pending installer itself may still be running, so inspection
                // of the old package alone cannot authorize another install.
                if !self
                    .codex_runtime_is_quiescent(&resources)
                    .map_err(|_| RuntimeLaunchReason::Uncertain)?
                {
                    return Err(RuntimeLaunchReason::Uncertain);
                }
                let mut stopped = resources.clone();
                stopped.running = false;
                if let Some(engine) = &mut stopped.private_engine {
                    engine.running = false;
                }
                let intent = Digest::of_json(&serde_json::json!({
                    "kind": "stop-interrupted-update", "resources": resources,
                }))
                .map_err(|_| RuntimeLaunchReason::OwnershipMismatch)?;
                let response = spacesuit_core::backend::invoke_recorded_operation(
                    self,
                    journal,
                    ProviderRequest {
                        operation_id: recovery_stop.clone(),
                        idempotency_key: execution
                            .effect_id("stop-interrupted-update-key")
                            .map_err(runtime_launch_effect_error)?,
                        intent_digest: intent,
                        payload: DockerFoundationRequest::Stop(resources.clone()),
                    },
                    &mut || clock().to_string(),
                )
                .map_err(runtime_launch_effect_error)?;
                let response = crate::accept_foundation_response(response)
                    .map_err(runtime_launch_effect_error)?;
                if !matches!(response.payload, DockerFoundationResponse::Workspace(ref observed)
                    if observed.as_ref() == &stopped)
                {
                    return Err(RuntimeLaunchReason::OwnershipMismatch);
                }
                // The recorded stop is later than the uncertain installation.
                // Repeating this exact stop/start after interruption is safe;
                // it never recreates compute or replaces retained storage.
                crate::lifecycle::start_observed_workspace(
                    self,
                    journal,
                    stopped,
                    &mut |_, _| execution.effect_id("restart-interrupted-update"),
                    &mut || clock().to_string(),
                )
                .map_err(runtime_launch_effect_error)?;
                if crate::inspect_codex_for_launch(self, &resources)
                    .map_err(runtime_launch_effect_error)?
                    != current
                    || !self
                        .codex_runtime_is_quiescent(&resources)
                        .map_err(|_| RuntimeLaunchReason::Uncertain)?
                {
                    return Err(RuntimeLaunchReason::Uncertain);
                }
                if current == update.previous {
                    journal
                        .append(
                            &clock().to_string(),
                            JournalEvent::ProviderObserved {
                                operation_id: request.operation_id.clone(),
                                disposition:
                                    spacesuit_core::host_control::ProviderDisposition::Failed,
                                receipt_digest: None,
                            },
                        )
                        .map_err(runtime_launch_effect_error)?;
                    journal
                        .append(
                            &clock().to_string(),
                            JournalEvent::Terminal {
                                operation_id: request.operation_id.clone(),
                                disposition:
                                    spacesuit_core::host_control::TerminalDisposition::Failed,
                            },
                        )
                        .map_err(runtime_launch_effect_error)?;
                }
            }
            let installed = current.release == update.release.release
                && current.runtime_digest == update.release.package_digest
                && current.architecture == update.release.architecture;
            if installed {
                let receipt = Digest::of_json(&serde_json::json!(current))
                    .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
                let mut timestamp = || clock().to_string();
                if !crate::lifecycle::completed_launch_effect(
                    journal,
                    &request,
                    &receipt,
                    &mut timestamp,
                )
                .map_err(runtime_launch_effect_error)?
                {
                    invoke_recorded_effect(journal, request, &mut timestamp, || Ok(((), receipt)))
                        .map_err(runtime_launch_effect_error)?;
                }
            } else {
                if current != update.previous
                    || crate::lifecycle::launch_effect_needs_inspection(
                        journal,
                        &request.operation_id,
                    )
                {
                    return Err(RuntimeLaunchReason::Uncertain);
                }
                if !self
                    .codex_runtime_is_quiescent(&resources)
                    .map_err(|_| RuntimeLaunchReason::Uncertain)?
                {
                    return Ok(retained(
                        Disposition::Deferred,
                        Some("the environment has active Codex work".into()),
                    ));
                }
                let archive = match self.download_codex_release(&resources, &update.release) {
                    Ok(archive) => archive,
                    Err(error) if !explicit => {
                        return Ok(retained(
                            Disposition::Deferred,
                            Some(error.message().into()),
                        ));
                    }
                    Err(error) => {
                        return Err(runtime_launch_effect_error(error.into_host_control()));
                    }
                };
                let payload = crate::CodexUpdateRequest::new(
                    resources.clone(),
                    update.release.release.clone(),
                    update.release.architecture,
                    update.release.package_digest.clone(),
                    archive,
                )
                .map_err(runtime_launch_effect_error)?;
                let response = spacesuit_core::backend::invoke_recorded_operation(
                    self,
                    journal,
                    ProviderRequest {
                        operation_id: request.operation_id,
                        idempotency_key: request.idempotency_key,
                        intent_digest: request.intent_digest,
                        payload: DockerFoundationRequest::UpdateCodex(Box::new(payload)),
                    },
                    &mut || clock().to_string(),
                )
                .map_err(runtime_launch_effect_error)?;
                if !explicit
                    && matches!(&response.payload, DockerFoundationResponse::Rejected(rejection)
                        if matches!(rejection.code, crate::FoundationRejectionCode::DkrProcessConflict
                            | crate::FoundationRejectionCode::DkrArtifactIntegrity))
                    && crate::inspect_codex_for_launch(self, &resources)
                        .map_err(runtime_launch_effect_error)?
                        == current
                {
                    return Ok(retained(
                        Disposition::Deferred,
                        Some(
                            "Codex update was deferred; the previous runtime remains active".into(),
                        ),
                    ));
                }
                let response = crate::accept_foundation_response(response)
                    .map_err(runtime_launch_effect_error)?;
                if !matches!(response.payload, DockerFoundationResponse::CodexRuntime(ref runtime)
                    if runtime.release == update.release.release
                        && runtime.runtime_digest == update.release.package_digest)
                {
                    return Err(RuntimeLaunchReason::Uncertain);
                }
            }
            Ok(CodexUpdateResult {
                disposition: Disposition::Updated,
                previous_release: update.previous.release,
                release: update.release.release,
                reason: None,
            })
        })()?;
        checkpoint.maintenance_result = Some(DockerRuntimeMaintenanceResult::CodexUpdate(result));
        commit(checkpoint.clone())
    }

    pub(crate) fn materialize_runtime_authentication(
        &mut self,
        journal: &mut impl OperationJournal,
        resources: &DockerResourceSet,
        authentication: spacesuit_core::projections::AuthenticationSnapshot,
        previous_source: Option<&spacesuit_core::projections::SourceVersion>,
        request: ProviderRequest<()>,
        clock: &mut impl FnMut() -> String,
    ) -> Result<(), HostControlError> {
        let receipt = request.intent_digest.clone();
        if crate::lifecycle::completed_launch_effect(journal, &request, &receipt, clock)? {
            return Ok(());
        }
        let inspected =
            crate::lifecycle::launch_effect_needs_inspection(journal, &request.operation_id);
        // A retained home may contain credentials refreshed by Codex itself.
        // Replaying the same host seed must preserve that file, including after
        // a lost journal acknowledgement of the no-op.
        let preserve = previous_source == Some(authentication.source_version())
            && self
                .has_codex_authentication(resources)
                .map_err(|_| HostControlError::partial_state())?;
        if inspected
            && !preserve
            && !self
                .codex_authentication_matches(resources, &authentication)
                .map_err(|_| HostControlError::partial_state())?
        {
            return Err(HostControlError::partial_state());
        }
        invoke_recorded_effect(journal, request, clock, || {
            if !inspected {
                self.seed_codex_authentication(resources, authentication, previous_source)?;
            }
            Ok(((), receipt))
        })
    }
}

fn runtime_launch_effect_error(error: HostControlError) -> RuntimeLaunchReason {
    error.into()
}

pub const DOCKER_RUNTIME_BACKEND_KIND: &str = "docker-v1";
pub const DOCKER_RUNTIME_REALIZATION_VERSION: &str = "1.0.0";

const BACKEND_STATE_VERSION: &str = "2.0.0";
const MAX_BACKEND_STATE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ENVIRONMENTS: usize = 4_096;
const MAX_REALIZATIONS: usize = MAX_ENVIRONMENTS;
// Reserved at both public entry points. The journal preserves this identity
// even if the Controller dies before the backend writes its pending record.
const SERVICE_RECOVERY_PREFIX: &str = "service-recovery-";

/// The lifecycle executor has journal metadata and a bounded owner channel,
/// never a journal file or mutable store. One append may be outstanding.
pub struct RuntimeExecutionJournal {
    records: Vec<JournalRecord>,
    requests: SyncSender<RuntimeJournalAppend>,
    failed: Option<HostControlError>,
    acknowledgement_timeout: Duration,
}

/// A metadata-only checkpoint. The owner checks operation scope, cancellation
/// and deadline before accepting a new intent; observations must still be saved
/// after an effect. Dropping or rejecting it does not authorize the next effect.
pub struct RuntimeJournalAppend {
    timestamp: String,
    event: JournalEvent,
    reply: SyncSender<Result<JournalRecord, HostControlError>>,
}

impl RuntimeExecutionJournal {
    #[must_use]
    pub fn channel(journal: &Journal) -> (Self, Receiver<RuntimeJournalAppend>) {
        Self::from_records(journal.records().to_vec())
    }

    #[must_use]
    pub fn from_records(records: Vec<JournalRecord>) -> (Self, Receiver<RuntimeJournalAppend>) {
        let (requests, receiver) = mpsc::sync_channel(1);
        (
            Self {
                records,
                requests,
                failed: None,
                acknowledgement_timeout: Duration::from_secs(30),
            },
            receiver,
        )
    }
}

impl OperationJournal for RuntimeExecutionJournal {
    fn records(&self) -> &[JournalRecord] {
        &self.records
    }

    fn append(&mut self, timestamp: &str, event: JournalEvent) -> Result<(), HostControlError> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        let (reply, acknowledgement) = mpsc::sync_channel(1);
        let result = self
            .requests
            .try_send(RuntimeJournalAppend {
                timestamp: timestamp.to_owned(),
                event,
                reply,
            })
            .map_err(|_| HostControlError::backend_failure(false))
            .and_then(|()| {
                acknowledgement
                    .recv_timeout(self.acknowledgement_timeout)
                    .map_err(|_| HostControlError::backend_failure(false))?
            });
        match result {
            Ok(record) => {
                self.records.push(record);
                Ok(())
            }
            Err(error) => {
                // A lost owner acknowledgement requires reopening, not another
                // effect using a stale view of what the owner may have saved.
                self.failed = Some(error.clone());
                Err(error)
            }
        }
    }
}

impl RuntimeJournalAppend {
    #[must_use]
    pub fn event(&self) -> &JournalEvent {
        &self.event
    }

    pub fn commit(self, journal: &mut Journal) -> Result<(), HostControlError> {
        let result = journal.append(self.timestamp, self.event).cloned();
        let _ = self.reply.send(result.clone());
        result.map(|_| ())
    }

    /// Production launch writes through the Controller's scoped and bounded
    /// store API. A raw file handle never bypasses its state/recovery checks.
    pub fn commit_runtime(
        self,
        controller: &mut RuntimeController,
        operation: &Id,
        attempt: u32,
        now_ms: u64,
    ) -> Result<(), spacesuit_core::runtime_control::RuntimeLaunchReason> {
        let result = controller.append_runtime_launch_event(operation, attempt, self.event, now_ms);
        let reply = result.clone().map_err(|_| {
            HostControlError::invalid("runtime launch effect was not accepted by its owner")
        });
        let _ = self.reply.send(reply);
        result.map(|_| ())
    }

    pub fn reject(self, error: HostControlError) {
        let _ = self.reply.send(Err(error));
    }

    pub fn commit_runtime_delete(
        self,
        controller: &mut RuntimeController,
        operation: &Id,
        now_ms: u64,
    ) -> Result<(), HostControlError> {
        let result = controller.append_runtime_delete_event(operation, self.event, now_ms);
        let _ = self.reply.send(result.clone());
        result.map(|_| ())
    }
}

#[cfg(test)]
mod execution_tests {
    use super::*;
    use spacesuit_core::{backend::invoke_recorded_operation, host_control::HostControlErrorCode};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
    };

    struct JournalFile(PathBuf);

    impl JournalFile {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "spacesuit-wp024-journal-{}-{}.jsonl",
                std::process::id(),
                jiff::Timestamp::now().as_nanosecond()
            ));
            File::create_new(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for JournalFile {
        fn drop(&mut self) {
            fs::remove_file(&self.0).unwrap();
        }
    }

    struct Effect {
        journal: PathBuf,
        calls: Arc<AtomicUsize>,
        stall: Option<(SyncSender<()>, Receiver<()>)>,
    }

    impl Provider for Effect {
        type Request = ();
        type Response = ();

        fn invoke(
            &mut self,
            request: ProviderRequest<()>,
        ) -> Result<ProviderResponse<()>, ProviderFailure> {
            let journal = Journal::open(&self.journal).unwrap();
            assert!(matches!(&journal.records().last().unwrap().event,
                JournalEvent::Intent { operation_id, .. } if operation_id == &request.operation_id));
            self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some((entered, release)) = self.stall.take() {
                entered.send(()).unwrap();
                release.recv_timeout(Duration::from_secs(2)).unwrap();
            }
            Ok(ProviderResponse {
                operation_id: request.operation_id,
                idempotency_key: request.idempotency_key,
                status: ProviderStatus::Succeeded,
                receipt_digest: Some(Digest::of_text("effect")),
                payload: (),
            })
        }
    }

    fn request(kind: &str) -> ProviderRequest<()> {
        ProviderRequest {
            operation_id: Id::new(kind).unwrap(),
            idempotency_key: Id::new(format!("{kind}-key")).unwrap(),
            intent_digest: Digest::of_text(kind),
            payload: (),
        }
    }

    fn clock() -> String {
        "2026-09-27T01:00:00Z".to_owned()
    }

    // TC-INT-HOST-CONTROL-001 I03: losing any owner acknowledgement stops the
    // executor. Once a provider call began, journal failure remains uncertain.
    #[test]
    fn i03_owner_acknowledgement_orders_effects_and_retains_uncertainty() {
        for (lost, private_helper) in
            (0..3).flat_map(|lost| [false, true].map(move |helper| (lost, helper)))
        {
            for commit_before_loss in [false, true] {
                let file = JournalFile::new();
                let mut journal = Journal::open(&file.0).unwrap();
                let (mut remote, requests) = RuntimeExecutionJournal::channel(&journal);
                let calls = Arc::new(AtomicUsize::new(0));
                let mut provider = Effect {
                    journal: file.0.clone(),
                    calls: Arc::clone(&calls),
                    stall: None,
                };
                let executor = thread::spawn(move || {
                    let result = if private_helper {
                        invoke_recorded_effect(&mut remote, request("create"), &mut clock, || {
                            provider.invoke(request("create")).map(|response| {
                                (response.payload, response.receipt_digest.unwrap())
                            })
                        })
                    } else {
                        invoke_recorded_operation(
                            &mut provider,
                            &mut remote,
                            request("create"),
                            &mut clock,
                        )
                        .map(|response| response.payload)
                    };
                    result.err().unwrap()
                });
                for index in 0..=lost {
                    let checkpoint = requests.recv_timeout(Duration::from_secs(2)).unwrap();
                    assert_eq!(calls.load(Ordering::SeqCst), usize::from(index > 0));
                    if index == lost {
                        if commit_before_loss {
                            journal
                                .append(checkpoint.timestamp.clone(), checkpoint.event.clone())
                                .unwrap();
                        }
                        drop(checkpoint);
                    } else {
                        checkpoint.commit(&mut journal).unwrap();
                    }
                }
                let error = executor.join().unwrap();
                assert_eq!(
                    error.code,
                    if lost == 0 {
                        HostControlErrorCode::BackendFailure
                    } else {
                        HostControlErrorCode::PartialState
                    }
                );
                assert_eq!(calls.load(Ordering::SeqCst), usize::from(lost > 0));
                assert!(matches!(
                    requests.try_recv(),
                    Err(mpsc::TryRecvError::Disconnected)
                ));
                let reopened = Journal::open(&file.0).unwrap();
                assert_eq!(reopened.records(), journal.records());
                assert_eq!(
                    reopened.records().len(),
                    lost + usize::from(commit_before_loss)
                );
            }
        }
    }

    // TC-INT-HOST-CONTROL-001 I04/I05: the owner remains free during a slow
    // effect and can reject the next intent without losing the first result.
    // Public status/cancel endpoints still require server integration evidence.
    #[test]
    fn i04_owner_can_cancel_the_next_effect_while_provider_is_stalled() {
        let file = JournalFile::new();
        let mut journal = Journal::open(&file.0).unwrap();
        let (mut remote, requests) = RuntimeExecutionJournal::channel(&journal);
        let (entered, in_effect) = mpsc::sync_channel(1);
        let (release, stalled) = mpsc::sync_channel(1);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut provider = Effect {
            journal: file.0.clone(),
            calls: Arc::clone(&calls),
            stall: Some((entered, stalled)),
        };
        let executor = thread::spawn(move || {
            invoke_recorded_operation(&mut provider, &mut remote, request("create"), &mut clock)
                .unwrap();
            invoke_recorded_operation(&mut provider, &mut remote, request("start"), &mut clock)
                .err()
                .unwrap()
        });
        requests
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .commit(&mut journal)
            .unwrap();
        in_effect.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(journal.records().len(), 1);
        assert!(!executor.is_finished());
        let cancel = HostControlError::invalid("operation cancelled");
        // Owner-side work runs while the provider is still waiting, without a
        // whole-launch mutex. Observations are accepted after cancellation.
        assert!(matches!(
            requests.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        release.send(()).unwrap();
        for _ in 0..2 {
            requests
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .commit(&mut journal)
                .unwrap();
        }
        let next = requests.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(
            matches!(next.event(), JournalEvent::Intent { operation_id, .. } if operation_id.as_str() == "start")
        );
        next.reject(cancel.clone());
        assert_eq!(executor.join().unwrap(), cancel);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(journal.records().len(), 3);
        assert_eq!(Journal::open(&file.0).unwrap().records(), journal.records());
    }

    // TC-INT-HOST-CONTROL-001 I03/I04: an owner that stops replying cannot leave
    // a worker waiting forever, or release a provider call after timeout.
    #[test]
    fn i03_missing_owner_acknowledgement_is_bounded_and_stops_execution() {
        let file = JournalFile::new();
        let mut journal = Journal::open(&file.0).unwrap();
        let (mut remote, requests) = RuntimeExecutionJournal::channel(&journal);
        remote.acknowledgement_timeout = Duration::from_millis(25);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut provider = Effect {
            journal: file.0.clone(),
            calls: Arc::clone(&calls),
            stall: None,
        };
        let executor = thread::spawn(move || {
            invoke_recorded_operation(&mut provider, &mut remote, request("create"), &mut clock)
                .err()
                .unwrap()
        });
        let intent = requests.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            executor.join().unwrap().code,
            HostControlErrorCode::BackendFailure
        );
        // Even a late durable intent cannot authorize an abandoned execution.
        intent.commit(&mut journal).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(journal.records().len(), 1);
        assert!(matches!(
            requests.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }
}

/// Exact, non-secret identity of an already provisioned environment.
/// The controller can start or stop that retained environment; this record is
/// deliberately not a second provisioning plan.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeRealization {
    pub contract_version: String,
    pub runtime_id: Id,
    pub project_id: Id,
    pub profile_id: Id,
    pub profile_generation: u64,
    pub target_fingerprint: Digest,
    pub plan_fingerprint: Digest,
    pub resource_set_fingerprint: Digest,
}

impl DockerRuntimeRealization {
    pub fn digest(&self) -> Result<Digest, HostControlError> {
        self.validate()?;
        Digest::of_json(&serde_json::to_value(self).map_err(|_| {
            HostControlError::invalid("Docker runtime realization cannot be serialized")
        })?)
        .map_err(|_| HostControlError::invalid("Docker runtime realization is not canonical"))
    }

    pub fn validate_for(
        &self,
        profile: &RegisteredEnvironmentProfile,
        target: &DockerTarget,
    ) -> Result<(), HostControlError> {
        self.validate()?;
        profile.validate()?;
        let backend_kind = Id::new(DOCKER_RUNTIME_BACKEND_KIND)?;
        if self.profile_id != profile.profile_id
            || self.runtime_id != profile.runtime_id
            || self.project_id != profile.project_id
            || self.profile_generation != profile.generation
            || profile.backend_kind != backend_kind
            || self.target_fingerprint != *target.fingerprint()
            || profile.realization_digest != self.digest()?
        {
            return Err(HostControlError::invalid(
                "Docker realization does not match its registered profile and target",
            ));
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if self.contract_version != DOCKER_RUNTIME_REALIZATION_VERSION
            || self.profile_generation == 0
        {
            return Err(HostControlError::invalid(
                "Docker runtime realization is invalid or unsupported",
            ));
        }
        Ok(())
    }

    /// Fingerprint every provisioned Docker identity and policy field while
    /// ignoring only observations that legitimately change across start/stop.
    pub fn fingerprint_imported_resources(
        resources: &DockerResourceSet,
    ) -> Result<Digest, HostControlError> {
        let mut value = serde_json::to_value(resources).map_err(|_| {
            HostControlError::invalid("imported Docker resources cannot be serialized")
        })?;
        let object = value.as_object_mut().ok_or_else(|| {
            HostControlError::invalid("imported Docker resources are not an object")
        })?;
        object.remove("running");
        object.remove("computeInstanceId");
        if let Some(engine) = object
            .get_mut("privateEngine")
            .and_then(serde_json::Value::as_object_mut)
        {
            engine.remove("running");
        }
        Digest::of_json(&value)
            .map_err(|_| HostControlError::invalid("imported Docker resources are not canonical"))
    }

    fn accepts_resources(&self, resources: &DockerResourceSet) -> bool {
        resources.owner_id == self.project_id
            && resources.target_fingerprint == self.target_fingerprint
            && Self::fingerprint_imported_resources(resources)
                .is_ok_and(|fingerprint| fingerprint == self.resource_set_fingerprint)
    }
}

/// Public, non-secret identities needed to restore one registered
/// environment's exact app-server and SSH readiness. The host private key
/// remains in retained CODEX_HOME and neither process IDs nor commands are
/// recorded here.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerEnvironmentReadinessRegistration {
    pub app_server_instance_id: Id,
    pub app_server_process_generation: u64,
    pub app_server_runtime_digest: Digest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_endpoint: Option<DockerDesktopSshEndpoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_host_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_authorized_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radio_authorized_public_key: Option<String>,
}

impl DockerEnvironmentReadinessRegistration {
    pub fn new(
        process: &AppServerProcess,
        ssh: &DockerDesktopSshReady,
        desktop_authorized_public_key: &[u8],
        radio_authorized_public_key: &[u8],
    ) -> Result<Self, HostControlError> {
        Self::for_clients(
            process,
            ssh,
            desktop_authorized_public_key,
            Some(radio_authorized_public_key),
        )
    }

    pub fn for_clients(
        process: &AppServerProcess,
        ssh: &DockerDesktopSshReady,
        desktop_authorized_public_key: &[u8],
        radio_authorized_public_key: Option<&[u8]>,
    ) -> Result<Self, HostControlError> {
        Self::for_authorized_clients(
            process,
            Some(ssh),
            Some(desktop_authorized_public_key),
            radio_authorized_public_key,
        )
    }

    pub fn for_runtime(
        process: &AppServerProcess,
        ssh: Option<&DockerDesktopSshReady>,
        radio_authorized_public_key: Option<&[u8]>,
    ) -> Result<Self, HostControlError> {
        Self::for_authorized_clients(process, ssh, None, radio_authorized_public_key)
    }

    fn for_authorized_clients(
        process: &AppServerProcess,
        ssh: Option<&DockerDesktopSshReady>,
        desktop_authorized_public_key: Option<&[u8]>,
        radio_authorized_public_key: Option<&[u8]>,
    ) -> Result<Self, HostControlError> {
        let desktop_authorized_public_key = desktop_authorized_public_key
            .map(|key| {
                normalize_ed25519_public_key(key).ok_or_else(|| {
                    HostControlError::invalid("desktop SSH public key is not an exact Ed25519 key")
                })
            })
            .transpose()?;
        let radio_authorized_public_key = radio_authorized_public_key
            .map(|key| {
                normalize_ed25519_public_key(key).ok_or_else(|| {
                    HostControlError::invalid("Radio SSH public key is not an exact Ed25519 key")
                })
            })
            .transpose()?;
        let registration = Self {
            app_server_instance_id: process.app_server_instance_id.clone(),
            app_server_process_generation: process.process_generation,
            app_server_runtime_digest: process.runtime_digest.clone(),
            ssh_endpoint: ssh.map(|ssh| ssh.endpoint.clone()),
            ssh_host_public_key: ssh.map(|ssh| ssh.host_public_key.clone()),
            desktop_authorized_public_key,
            radio_authorized_public_key,
        };
        if !process.running {
            return Err(HostControlError::invalid(
                "readiness registration requires an observed running app-server",
            ));
        }
        registration.validate()?;
        Ok(registration)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        let endpoint_valid = self.ssh_endpoint.as_ref().is_none_or(|endpoint| {
            endpoint.host_port != 0
                && endpoint
                    .host_address
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        });
        let exact_host_key = self
            .ssh_host_public_key
            .as_ref()
            .is_none_or(|key| normalize_ed25519_public_key(key.as_bytes()).as_ref() == Some(key));
        let exact_desktop_key = self
            .desktop_authorized_public_key
            .as_ref()
            .is_none_or(|key| {
                normalize_ed25519_public_key(key.as_bytes()).as_deref() == Some(key.as_str())
            });
        let exact_radio_key = self.radio_authorized_public_key.as_ref().is_none_or(|key| {
            normalize_ed25519_public_key(key.as_bytes()).as_deref() == Some(key.as_str())
        });
        if self.app_server_process_generation == 0
            || !endpoint_valid
            || self.ssh_endpoint.is_some() != self.ssh_host_public_key.is_some()
            || self.ssh_endpoint.is_some()
                != (self.desktop_authorized_public_key.is_some()
                    || self.radio_authorized_public_key.is_some())
            || !exact_host_key
            || !exact_desktop_key
            || !exact_radio_key
            || self
                .radio_authorized_public_key
                .as_ref()
                .is_some_and(|key| self.desktop_authorized_public_key.as_ref() == Some(key))
            || self.ssh_host_public_key.as_ref().is_some_and(|key| {
                self.desktop_authorized_public_key.as_ref() == Some(key)
                    || self.radio_authorized_public_key.as_ref() == Some(key)
            })
        {
            return Err(HostControlError::invalid(
                "Docker environment readiness registration is invalid",
            ));
        }
        Ok(())
    }

    fn validate_for_resources(
        &self,
        resources: &DockerResourceSet,
    ) -> Result<(), HostControlError> {
        self.validate()?;
        let network_topology_is_valid = match &self.radio_authorized_public_key {
            Some(_) => resources
                .private_control_ingress
                .as_ref()
                .is_some_and(|route| {
                    PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected)
                }),
            None => resources.private_control_ingress.is_none(),
        } && resources.network_name.is_some()
            && resources.network_ownership.is_some();
        if self
            .ssh_endpoint
            .as_ref()
            .is_some_and(|endpoint| endpoint.runtime_user != resources.runtime_user)
            || !network_topology_is_valid
        {
            return Err(HostControlError::invalid(
                "Docker lifecycle readiness does not match the environment network topology",
            ));
        }
        Ok(())
    }

    fn app_server_request(
        &self,
        resources: DockerResourceSet,
        process_generation: u64,
    ) -> Result<AppServerRequest, HostControlError> {
        AppServerRequest::new(
            resources,
            self.app_server_instance_id.clone(),
            process_generation,
            self.app_server_runtime_digest.clone(),
        )
    }

    fn matches_process(
        &self,
        resources: &DockerResourceSet,
        process: &AppServerProcess,
        process_generation: u64,
    ) -> bool {
        process.running && self.matches_process_identity(resources, process, process_generation)
    }

    fn matches_process_identity(
        &self,
        resources: &DockerResourceSet,
        process: &AppServerProcess,
        process_generation: u64,
    ) -> bool {
        process.app_server_instance_id == self.app_server_instance_id
            && process.process_generation == process_generation
            && process.primary_container_id == resources.container_ownership.resource_id
            && process.runtime_digest == self.app_server_runtime_digest
    }

    fn restored(
        &self,
        resources: &DockerResourceSet,
        process_generation: u64,
        ssh: &DockerDesktopSshReady,
    ) -> Result<Self, HostControlError> {
        if Some(&ssh.host_public_key) != self.ssh_host_public_key.as_ref() {
            return Err(HostControlError::invalid(
                "restored Docker SSH host identity changed",
            ));
        }
        let mut restored = self.clone();
        restored.app_server_process_generation = process_generation;
        restored.ssh_endpoint = Some(ssh.endpoint.clone());
        restored.validate_for_resources(resources)?;
        Ok(restored)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DockerEnvironmentState {
    realization_digest: Digest,
    environment_generation: u64,
    readiness: DockerEnvironmentReadinessRegistration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_desktop_public_key: Option<String>,
    resources: DockerResourceSet,
    /// Applied inputs needed to reconfigure this Controller-managed environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    applied: Option<DockerRuntimeAppliedState>,
    /// The immutable resource ledger remains available for exact cleanup/rebuild.
    /// These handles have already been removed by a confirmed component operation.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    removed_resource_ids: BTreeSet<Id>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeAppliedState {
    pub plan_fingerprint: Digest,
    pub workspace: WorkspacePlan,
    pub source_digest: Option<Digest>,
    pub authentication_source_version: Option<String>,
    pub files: Vec<crate::DockerProjectionFileRecord>,
    pub codex_runtime: Option<CodexRuntimeIdentity>,
}

impl DockerRuntimeAppliedState {
    fn validate_for(
        &self,
        resources: &DockerResourceSet,
        plan: &Digest,
    ) -> Result<(), HostControlError> {
        if &self.plan_fingerprint != plan
            || self.workspace.runtime_path() != "/workspace"
            || self.workspace.workspace_id() != resources.workspace_id.as_str()
            || self.codex_runtime.as_ref().is_some_and(|runtime| {
                runtime.primary_container_id != resources.container_ownership.resource_id
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Some(version) = &self.authentication_source_version {
            spacesuit_core::projections::SourceVersion::parse(version)
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeClientRequest {
    pub contract_version: String,
    pub runtime_id: Id,
    pub project_id: Id,
    pub environment_id: Id,
    pub public_key: String,
}

/// Inspected connection facts. This snapshot grants no lifecycle ownership.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeClientConnection {
    pub runtime_id: Id,
    pub environment_generation: u64,
    pub plan_fingerprint: Digest,
    pub public_key: String,
    pub resources: DockerResourceSet,
    pub runtime: CodexRuntimeIdentity,
    pub process: AppServerProcess,
    pub ssh: DockerDesktopSshReady,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
/// Docker-specific restart progress needed to recover the exact sequence of
/// primary-container stop/start, app-server restoration, and SSH readiness.
/// The controller journal remains the provider-neutral idempotency record; it
/// cannot replace this state without absorbing Docker resource handles and
/// coupling the core controller to this backend.
struct PendingDockerMutation {
    request: RuntimeControllerRequest,
    realization_digest: Digest,
    environment_generation: u64,
    target_app_server_process_generation: u64,
    prior: DockerResourceSet,
    resources: Option<DockerResourceSet>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    recovery_only: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DockerRuntimeBackendState {
    contract_version: String,
    target: DockerTarget,
    realizations: BTreeMap<Digest, DockerRuntimeRealization>,
    environments: BTreeMap<Id, DockerEnvironmentState>,
    pending: Option<PendingDockerMutation>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    launches: BTreeMap<Id, DockerRuntimeLaunchCheckpoint>,
}

/// Private backend half of launch progress. It contains resolved source and
/// resource identity, never copied input or credential bytes. The Controller
/// owner saves it before acknowledging the matching core checkpoint.
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeLaunchCheckpoint {
    operation_id: Id,
    // Provider identities stay with retained work across explicit retries.
    attempt: u32,
    project_id: Id,
    environment_id: Id,
    environment_instance_id: EnvironmentInstanceId,
    definition_revision: u64,
    plan_fingerprint: Digest,
    image_identity: Digest,
    workspace: WorkspacePlan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_digest: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    authentication_source_version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<crate::DockerProjectionFileRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior: Option<Box<DockerRuntimeLaunchPrior>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resources: Option<DockerResourceSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    readiness: Option<DockerEnvironmentReadinessRegistration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    codex_runtime: Option<CodexRuntimeIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    codex_update: Option<DockerRuntimeCodexUpdate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maintenance_result: Option<DockerRuntimeMaintenanceResult>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    completed: bool,
}

/// Frozen existing state for the same launch executor. No host path or writable
/// store handle crosses into the worker, and no separate rebuild journal exists.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeLaunchPrior {
    environment: DockerEnvironmentState,
    plan_fingerprint: Digest,
    workspace: WorkspacePlan,
    source_digest: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    authentication_source_version: Option<String>,
    files: Vec<crate::DockerProjectionFileRecord>,
    codex_runtime: Option<CodexRuntimeIdentity>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DockerRuntimeCodexUpdate {
    previous: CodexRuntimeIdentity,
    release: crate::OfficialCodexRelease,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "operation", content = "result", rename_all = "kebab-case")]
pub enum DockerRuntimeMaintenanceResult {
    #[serde(rename = "update-codex")]
    CodexUpdate(crate::CodexUpdateResult),
    SyncGenerated(Vec<spacesuit_core::projections::MaterializationReceipt>),
    Recreate(spacesuit_core::operations::DestructiveResult),
}

impl std::fmt::Debug for DockerRuntimeLaunchCheckpoint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DockerRuntimeLaunchCheckpoint([PRIVATE])")
    }
}

impl DockerRuntimeLaunchCheckpoint {
    pub fn inputs(
        execution: &RuntimeLaunchExecution,
        plan_fingerprint: Digest,
        image_identity: Digest,
        workspace: WorkspacePlan,
    ) -> Self {
        Self {
            operation_id: execution.receipt.operation_id.clone(),
            attempt: execution.effect_attempt(),
            project_id: execution.request.project_id.clone(),
            environment_id: execution.receipt.environment_id.clone(),
            environment_instance_id: execution.environment_instance_id.clone(),
            definition_revision: execution.receipt.definition_revision,
            plan_fingerprint,
            image_identity,
            workspace,
            source_digest: None,
            authentication_source_version: None,
            files: Vec::new(),
            prior: None,
            resources: None,
            readiness: None,
            codex_runtime: None,
            codex_update: None,
            maintenance_result: None,
            completed: false,
        }
    }

    #[must_use]
    pub fn workspace(&self) -> &WorkspacePlan {
        &self.workspace
    }

    #[must_use]
    pub fn resources(&self) -> Option<&DockerResourceSet> {
        self.resources.as_ref()
    }

    pub fn with_resources(mut self, resources: DockerResourceSet) -> Self {
        self.resources = Some(resources);
        self
    }

    pub fn with_services(
        mut self,
        readiness: DockerEnvironmentReadinessRegistration,
        runtime: CodexRuntimeIdentity,
    ) -> Self {
        self.readiness = Some(readiness);
        self.codex_runtime = Some(runtime);
        self
    }

    fn environment_generation(&self) -> Result<u64, RuntimeLaunchReason> {
        let Some(prior) = &self.prior else {
            return Ok(1);
        };
        let resources = self
            .resources
            .as_ref()
            .ok_or(RuntimeLaunchReason::OperationConflict)?;
        if crate::compute_instance_was_reused(&prior.environment.resources, resources) {
            Ok(prior.environment.environment_generation)
        } else {
            prior
                .environment
                .environment_generation
                .checked_add(1)
                .ok_or(RuntimeLaunchReason::OperationConflict)
        }
    }

    fn core_checkpoint(&self) -> Result<RuntimeLaunchCheckpoint, RuntimeLaunchReason> {
        let value =
            serde_json::to_value(self).map_err(|_| RuntimeLaunchReason::OperationConflict)?;
        Ok(RuntimeLaunchCheckpoint {
            stage: if self.completed {
                RuntimeLaunchStage::Completed
            } else if self.readiness.is_some() {
                RuntimeLaunchStage::ServicesReady
            } else if self.resources.is_some() {
                RuntimeLaunchStage::ResourcesReady
            } else {
                RuntimeLaunchStage::InputsReady
            },
            backend_state_digest: Digest::of_json(&value)
                .map_err(|_| RuntimeLaunchReason::OperationConflict)?,
            session_endpoint: self.readiness.as_ref().filter(|ready| ready.radio_authorized_public_key.is_some()).map(|readiness| {
                let resources = self.resources.as_ref().ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
                let runtime = self.codex_runtime.as_ref().ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
                Ok::<_, RuntimeLaunchReason>(spacesuit_core::runtime_control::RuntimeSessionEndpoint {
                    kind: spacesuit_core::runtime_control::RuntimeSessionKind::DockerPrivateSession,
                    container_id: resources.container_ownership.resource_id.clone(),
                    network_id: resources.network_ownership.as_ref().ok_or(RuntimeLaunchReason::OwnershipMismatch)?.resource_id.clone(),
                    port: resources.private_control_ingress.as_ref().ok_or(RuntimeLaunchReason::OwnershipMismatch)?.environment_port,
                    host_public_key: readiness.ssh_host_public_key.clone().ok_or(RuntimeLaunchReason::OwnershipMismatch)?,
                    user: resources.runtime_user.as_str().to_owned(),
                    environment_generation: self.environment_generation()?,
                    app_server_instance_id: readiness.app_server_instance_id.clone(),
                    app_server_process_generation: readiness.app_server_process_generation,
                    plan_fingerprint: self.plan_fingerprint.clone(),
                    codex_release: runtime.release.clone(),
                    codex_runtime_digest: runtime.runtime_digest.clone(),
                    architecture: match runtime.architecture {
                        crate::DockerHostArchitecture::Amd64 => spacesuit_core::operations::TargetArchitecture::Amd64,
                        crate::DockerHostArchitecture::Arm64 => spacesuit_core::operations::TargetArchitecture::Arm64,
                    },
                })
            }).transpose()?,
        })
    }

    fn validate(&self, target: &DockerTarget) -> Result<(), HostControlError> {
        for id in [&self.operation_id, &self.project_id, &self.environment_id] {
            Id::new(id.as_str())?;
        }
        if let Some(release) = &self.codex_update {
            release
                .release
                .validate()
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
            if release.previous.architecture != release.release.architecture
                || self.resources.as_ref().is_none_or(|resources| {
                    resources.container_ownership.resource_id
                        != release.previous.primary_container_id
                })
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        for version in self.authentication_source_version.iter().chain(
            self.prior
                .iter()
                .filter_map(|prior| prior.authentication_source_version.as_ref()),
        ) {
            spacesuit_core::projections::SourceVersion::parse(version)
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
        }
        let expected = spacesuit_core::environment::derive_environment_id(
            self.project_id.as_str(),
            &self.environment_instance_id,
        )
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if self.attempt == 0
            || self.definition_revision == 0
            || self.environment_id.as_str() != expected
            || self.workspace.runtime_path() != "/workspace"
            || Id::new(self.workspace.workspace_id()).is_err()
            || (self.completed && self.readiness.is_none())
            || self.readiness.is_some() != self.codex_runtime.is_some()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Some(resources) = &self.resources {
            if resources.owner_id != self.project_id
                || resources.environment_id != self.environment_id
                || resources.environment_instance_id != self.environment_instance_id
                || &resources.creation_nonce
                    != self.prior.as_ref().map_or(&self.operation_id, |prior| {
                        &prior.environment.resources.creation_nonce
                    })
                || resources.workspace_id.as_str() != self.workspace.workspace_id()
                || resources.image.digest() != self.image_identity
                || resources.target_fingerprint != *target.fingerprint()
                || resources.network_access != crate::DockerNetworkAccess::Unrestricted
                || !resources.running
                || resources.compute_instance_id.is_none()
                || resources
                    .private_engine
                    .as_ref()
                    .is_some_and(|engine| !engine.running)
                || resources.pending_storage_predecessor.is_some()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            for ownership in std::iter::once(&resources.container_ownership)
                .chain(resources.volume_ownership.iter())
                .chain(resources.codex_session_volume_ownership.iter())
                .chain(resources.network_ownership.iter())
                .chain(resources.private_engine.iter().flat_map(|engine| {
                    [
                        &engine.container_ownership,
                        &engine.state_volume_ownership,
                        &engine.socket_volume_ownership,
                    ]
                }))
            {
                if ownership.owner_id != self.project_id
                    || &ownership.creation_nonce
                        != self.prior.as_ref().map_or(&self.operation_id, |prior| {
                            &prior.environment.resources.creation_nonce
                        })
                {
                    return Err(HostControlError::provider_contract_mismatch());
                }
            }
        }
        if let Some(readiness) = &self.readiness {
            let runtime = self
                .codex_runtime
                .as_ref()
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            if self.resources.as_ref().is_none_or(|resources| {
                runtime.primary_container_id != resources.container_ownership.resource_id
            }) {
                return Err(HostControlError::provider_contract_mismatch());
            }
            readiness.validate_for_resources(
                self.resources
                    .as_ref()
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
            )?;
            if let Some(endpoint) = self
                .core_checkpoint()
                .map_err(|_| HostControlError::provider_contract_mismatch())?
                .session_endpoint
            {
                endpoint.validate()?;
            }
        }
        Ok(())
    }

    fn validate_for(
        &self,
        execution: &RuntimeLaunchExecution,
        target: &DockerTarget,
    ) -> Result<(), RuntimeLaunchReason> {
        self.validate(target)
            .map_err(|_| RuntimeLaunchReason::OwnershipMismatch)?;
        let maintenance = execution
            .request
            .reconfigure
            .as_ref()
            .and_then(|target| target.maintenance);
        if self
            .maintenance_result
            .as_ref()
            .is_some_and(|result| match result {
                // Recreate results are derived from the owner's cleanup journal.
                DockerRuntimeMaintenanceResult::Recreate(_) => true,
                DockerRuntimeMaintenanceResult::SyncGenerated(_) => {
                    maintenance != Some(RuntimeMaintenance::SyncGenerated)
                }
                DockerRuntimeMaintenanceResult::CodexUpdate(_) => matches!(
                    maintenance,
                    Some(
                        RuntimeMaintenance::SyncGenerated
                            | RuntimeMaintenance::RefreshAuthentication
                    )
                ),
            })
        {
            return Err(RuntimeLaunchReason::OwnershipMismatch);
        }
        if self.operation_id != execution.receipt.operation_id
            || self.attempt != execution.effect_attempt()
            || self.project_id != execution.request.project_id
            || self.environment_id != execution.receipt.environment_id
            || self.environment_instance_id != execution.environment_instance_id
            || self.definition_revision != execution.receipt.definition_revision
            || self.prior.as_ref().is_some_and(|prior| {
                execution
                    .prior_environment
                    .as_ref()
                    .is_none_or(|environment| {
                        prior.environment.resources.container_ownership != environment.ownership
                            || prior.environment.environment_generation
                                != environment.environment_generation
                    })
            })
            || self.prior.is_some() != execution.prior_environment.is_some()
            || self.resources.as_ref().is_some_and(|resources| {
                resources.private_control_ingress.is_some()
                    != execution.request.session_public_key.is_some()
            })
            || self.readiness.as_ref().is_some_and(|ready| {
                ready.desktop_authorized_public_key.as_ref()
                    != self.prior.as_ref().and_then(|prior| {
                        prior
                            .environment
                            .readiness
                            .desktop_authorized_public_key
                            .as_ref()
                    })
                    || ready.radio_authorized_public_key != execution.request.session_public_key
            })
        {
            return Err(RuntimeLaunchReason::OwnershipMismatch);
        }
        Ok(())
    }

    fn succeeds(&self, prior: &Self) -> bool {
        if self == prior {
            return true;
        }
        let mut prior_stage = self.clone();
        if self.readiness.is_none()
            && prior.resources.is_some()
            && prior.maintenance_result.is_none()
            && (self.maintenance_result.is_some()
                || (prior.codex_update.is_none() && self.codex_update.is_some()))
        {
            if prior.codex_update.is_some() && self.codex_update != prior.codex_update {
                return false;
            }
            prior_stage.codex_update = prior.codex_update.clone();
            prior_stage.maintenance_result = None;
            &prior_stage == prior
        } else if self.completed && !prior.completed {
            prior_stage.completed = false;
            prior.readiness.is_some() && &prior_stage == prior
        } else if self.readiness.is_some() && prior.readiness.is_none() {
            prior_stage.readiness = None;
            prior_stage.codex_runtime = None;
            prior.resources.is_some() && &prior_stage == prior
        } else if self.resources.is_some() && prior.resources.is_none() {
            prior_stage.resources = None;
            &prior_stage == prior
        } else {
            false
        }
    }
}

impl DockerRuntimeBackendState {
    fn new(target: DockerTarget) -> Self {
        Self {
            contract_version: BACKEND_STATE_VERSION.to_owned(),
            target,
            realizations: BTreeMap::new(),
            environments: BTreeMap::new(),
            pending: None,
            launches: BTreeMap::new(),
        }
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if self.contract_version != BACKEND_STATE_VERSION
            || self.realizations.len() > MAX_REALIZATIONS
            || self.environments.len() > MAX_ENVIRONMENTS
            // One applied checkpoint and one unfinished reconfiguration per
            // environment; successful replacement retires its predecessor.
            || self.launches.len() > 2 * MAX_ENVIRONMENTS
        {
            return Err(HostControlError::invalid(
                "Docker runtime backend state is invalid or exceeds its bound",
            ));
        }
        for (digest, realization) in &self.realizations {
            if realization.digest()? != *digest
                || realization.target_fingerprint != *self.target.fingerprint()
            {
                return Err(HostControlError::invalid(
                    "Docker runtime realization registry is inconsistent",
                ));
            }
        }
        for (environment_id, environment) in &self.environments {
            validate_environment_state(self, environment_id, environment)?;
        }
        for (operation, launch) in &self.launches {
            launch.validate(&self.target)?;
            if operation != &launch.operation_id {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        if let Some(pending) = &self.pending {
            pending.request.validate().map_err(|_| {
                HostControlError::invalid("pending Docker runtime request is invalid")
            })?;
            let realization = self.realizations.get(&pending.realization_digest);
            let registered = self.environments.get(&pending.request.environment_id);
            let operation_shape = match pending.request.operation {
                RuntimeControllerOperation::RestartEnvironment => {
                    registered.is_some_and(|environment| {
                        environment.environment_generation.checked_add(1)
                            == Some(pending.environment_generation)
                            && pending.request.expected_environment_generation
                                == Some(environment.environment_generation)
                    })
                }
                RuntimeControllerOperation::ObserveEnvironment
                | RuntimeControllerOperation::StopEnvironment
                | RuntimeControllerOperation::DeleteEnvironment => false,
            };
            let resources_are_valid = |resources: &DockerResourceSet| {
                realization.is_some_and(|realization| {
                    resources.environment_id == pending.request.environment_id
                        && resources.owner_id == realization.project_id
                        && resources.target_fingerprint == *self.target.fingerprint()
                        && realization.accepts_resources(resources)
                })
            };
            if pending.request.environment_id.as_str().is_empty()
                || pending.environment_generation == 0
                || pending.target_app_server_process_generation == 0
                || registered.is_none_or(|environment| {
                    environment.realization_digest != pending.realization_digest
                        || environment
                            .readiness
                            .app_server_process_generation
                            .checked_add(1)
                            != Some(pending.target_app_server_process_generation)
                })
                || realization.is_none_or(|realization| {
                    pending.request.runtime_id != realization.runtime_id
                        || pending.request.project_id.as_ref() != Some(&realization.project_id)
                        || pending.request.profile_generation
                            != Some(realization.profile_generation)
                })
                || !operation_shape
                || pending.recovery_only != is_service_recovery(&pending.request)
                || (pending.recovery_only
                    && pending.resources.as_ref().is_none_or(|resources| {
                        !resources.running
                            || resources.network_access == crate::DockerNetworkAccess::Isolated
                    }))
                || pending.resources.as_ref().is_some_and(|resources| {
                    resources.creation_nonce != pending.prior.creation_nonce
                        || resources.container_ownership != pending.prior.container_ownership
                        || !resources_are_valid(resources)
                })
                || !resources_are_valid(&pending.prior)
            {
                return Err(HostControlError::invalid(
                    "pending Docker runtime mutation is inconsistent",
                ));
            }
        }
        Ok(())
    }
}

fn validate_environment_state(
    state: &DockerRuntimeBackendState,
    environment_id: &Id,
    environment: &DockerEnvironmentState,
) -> Result<(), HostControlError> {
    let resources = &environment.resources;
    let realization = state.realizations.get(&environment.realization_digest);
    if let Some(applied) = &environment.applied {
        let realization = realization.ok_or_else(HostControlError::provider_contract_mismatch)?;
        applied.validate_for(resources, &realization.plan_fingerprint)?;
    }
    environment.readiness.validate_for_resources(resources)?;
    let known = crate::lifecycle::resource_observations(resources)?
        .into_iter()
        .map(|resource| resource.recorded_ownership.resource_id)
        .collect::<BTreeSet<_>>();
    if !environment.removed_resource_ids.is_subset(&known)
        || (!environment.removed_resource_ids.is_empty()
            && (resources.running
                || resources
                    .private_engine
                    .as_ref()
                    .is_some_and(|engine| engine.running)))
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    if let Some(key) = &environment.pending_desktop_public_key
        && (normalize_ed25519_public_key(key.as_bytes()).as_ref() != Some(key)
            || Some(key) == environment.readiness.radio_authorized_public_key.as_ref()
            || Some(key) == environment.readiness.ssh_host_public_key.as_ref())
    {
        return Err(HostControlError::invalid("pending client key is invalid"));
    }
    if environment.environment_generation == 0
        || environment_id != &resources.environment_id
        || resources.target_fingerprint != *state.target.fingerprint()
        || resources.owner_id != resources.container_ownership.owner_id
        || resources.creation_nonce != resources.container_ownership.creation_nonce
        || realization.is_none_or(|realization| {
            realization.project_id != resources.owner_id
                || realization.target_fingerprint != resources.target_fingerprint
                || !realization.accepts_resources(resources)
        })
    {
        Err(HostControlError::invalid(
            "Docker runtime environment record is inconsistent",
        ))
    } else {
        Ok(())
    }
}

// Container-local storage follows the proven compute lineage after transfer;
// independently owned volumes must retain their exact ownership receipts.
fn retained_resource_lineage_matches(
    current: &DockerResourceSet,
    next: &DockerResourceSet,
) -> bool {
    current.owner_id == next.owner_id
        && current.environment_id == next.environment_id
        && current.target_fingerprint == next.target_fingerprint
        && current.environment_instance_id == next.environment_instance_id
        && current.workspace_id == next.workspace_id
        && current.creation_nonce == next.creation_nonce
        && current.runtime_user == next.runtime_user
        && current.volume_name == next.volume_name
        && current.codex_session_volume_name == next.codex_session_volume_name
        && current.network_name == next.network_name
        && current.private_control_ingress == next.private_control_ingress
        && match (&current.private_engine, &next.private_engine) {
            (Some(current), Some(next)) => {
                let mut current = current.clone();
                current.running = next.running;
                current == *next
            }
            (None, None) => true,
            _ => false,
        }
        && require_same_ownership_lineage(&current.container_ownership, &next.container_ownership)
            .is_ok()
        && current.volume_ownership == next.volume_ownership
        && current.codex_session_volume_ownership == next.codex_session_volume_ownership
        && match (&current.network_ownership, &next.network_ownership) {
            (Some(current), Some(next)) => require_exact_ownership(current, next).is_ok(),
            (None, None) => true,
            _ => false,
        }
}

struct DockerBackendStore {
    root: PathBuf,
    state_path: PathBuf,
    requires_reopen: Cell<bool>,
}

impl DockerBackendStore {
    fn commit_retained_checkpoint(
        &self,
        state: &mut DockerRuntimeBackendState,
        job: &DockerRetainedExecution,
        checkpoint: DockerRetainedCheckpoint,
    ) -> Result<(), HostControlError> {
        let mut next = state.clone();
        if next
            .pending
            .as_ref()
            .is_some_and(|pending| pending.request != job.core.request)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        match checkpoint.0 {
            RetainedCheckpoint::Restart(pending) => {
                if job.core.request.operation != RuntimeControllerOperation::RestartEnvironment
                    || pending.request != job.core.request
                    || pending.realization_digest != job.core.profile.realization_digest
                    || pending.prior.container_ownership
                        != job.environment.resources.container_ownership
                    || !job.realization.accepts_resources(&pending.prior)
                    || job.core.environment.environment_generation.checked_add(1)
                        != Some(pending.environment_generation)
                {
                    return Err(HostControlError::provider_contract_mismatch());
                }
                next.pending = Some(*pending);
            }
            RetainedCheckpoint::Complete(environment) => {
                let restart =
                    job.core.request.operation == RuntimeControllerOperation::RestartEnvironment;
                let expected_generation = job
                    .core
                    .environment
                    .environment_generation
                    .checked_add(u64::from(restart));
                let expected_process = job
                    .environment
                    .readiness
                    .app_server_process_generation
                    .checked_add(u64::from(restart));
                if environment.realization_digest != job.core.profile.realization_digest
                    || Some(environment.environment_generation) != expected_generation
                    || Some(environment.readiness.app_server_process_generation) != expected_process
                    || environment.resources.container_ownership
                        != job.environment.resources.container_ownership
                    || !job.realization.accepts_resources(&environment.resources)
                    || environment.resources.running != restart
                    || (restart && next.pending.is_none())
                {
                    return Err(HostControlError::provider_contract_mismatch());
                }
                environment
                    .readiness
                    .validate_for_resources(&environment.resources)?;
                next.environments
                    .insert(job.core.request.environment_id.clone(), *environment);
                next.pending = None;
            }
        }
        self.save(&next)?;
        *state = next;
        Ok(())
    }

    fn open(
        root: impl Into<PathBuf>,
        target: DockerTarget,
    ) -> Result<(Self, DockerRuntimeBackendState), HostControlError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(HostControlError::invalid(
                "Docker runtime backend state root must be absolute",
            ));
        }
        ensure_private_directory(&root)?;
        let state_path = root.join("docker-runtime-state.json");
        reject_irregular_file(&state_path)?;
        recover_state_replace(&state_path)?;
        let state = if state_path.exists() {
            read_backend_state(&state_path)?
        } else {
            DockerRuntimeBackendState::new(target.clone())
        };
        state.validate()?;
        if state.target != target {
            return Err(HostControlError::invalid(
                "Docker runtime backend target changed",
            ));
        }
        Ok((
            Self {
                root,
                state_path,
                requires_reopen: Cell::new(false),
            },
            state,
        ))
    }

    fn ensure_writable(&self) -> Result<(), HostControlError> {
        if self.requires_reopen.get() {
            Err(HostControlError::invalid(
                "Docker runtime state requires reopening after an uncertain write",
            ))
        } else {
            Ok(())
        }
    }

    fn save(&self, state: &DockerRuntimeBackendState) -> Result<(), HostControlError> {
        self.save_with_directory_sync(state, sync_directory)
    }

    fn save_with_directory_sync(
        &self,
        state: &DockerRuntimeBackendState,
        sync: impl FnOnce(&Path) -> Result<(), HostControlError>,
    ) -> Result<(), HostControlError> {
        self.ensure_writable()?;
        state.validate()?;
        let bytes = serde_json::to_vec(state).map_err(|_| {
            HostControlError::invalid("Docker runtime backend state cannot serialize")
        })?;
        if bytes.len() as u64 > MAX_BACKEND_STATE_BYTES {
            return Err(HostControlError::invalid(
                "Docker runtime backend state exceeds its byte bound",
            ));
        }
        let result = (|| {
            recover_state_replace(&self.state_path)?;
            let stage = self.state_path.with_extension("json.new");
            let backup = self.state_path.with_extension("json.previous");
            write_new_file(&stage, &bytes)?;
            if self.state_path.exists() {
                fs::rename(&self.state_path, &backup).map_err(|error| storage_failure(&error))?;
            }
            if let Err(error) = fs::rename(&stage, &self.state_path) {
                if backup.exists() && !self.state_path.exists() {
                    let _ = fs::rename(&backup, &self.state_path);
                }
                return Err(storage_failure(&error));
            }
            sync(&self.root)?;
            if backup.exists() {
                fs::remove_file(&backup).map_err(|error| storage_failure(&error))?;
            }
            Ok(())
        })();
        if result.is_err() {
            self.requires_reopen.set(true);
        }
        result
    }
}

trait DockerLifecycle: Send {
    fn discover_app_server(
        &mut self,
        resources: &DockerResourceSet,
        instance_id: &Id,
        runtime_digest: &Digest,
    ) -> Result<Option<AppServerProcess>, ProviderFailure>;

    fn observe_cleanup_resources(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure>;

    fn fresh_resources_absent(
        &mut self,
        _project: &Id,
        _environment: &Id,
    ) -> Result<bool, ProviderFailure> {
        Err(ProviderFailure {
            retryable: false,
            may_have_mutated: true,
        })
    }
    fn invoke(
        &mut self,
        request: ProviderRequest<DockerFoundationRequest>,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, ProviderFailure>;

    fn restore_environment_ssh(
        &mut self,
        resources: &DockerResourceSet,
        process: &AppServerProcess,
        readiness: &DockerEnvironmentReadinessRegistration,
        environment_generation: u64,
    ) -> Result<DockerDesktopSshReady, ProviderFailure>;
}

impl DockerLifecycle for DockerFoundationProvider {
    fn discover_app_server(
        &mut self,
        resources: &DockerResourceSet,
        instance_id: &Id,
        runtime_digest: &Digest,
    ) -> Result<Option<AppServerProcess>, ProviderFailure> {
        DockerFoundationProvider::discover_app_server(self, resources, instance_id, runtime_digest)
    }

    fn observe_cleanup_resources(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        DockerFoundationProvider::observe_cleanup_resources(self, resources)
    }

    fn fresh_resources_absent(
        &mut self,
        project: &Id,
        environment: &Id,
    ) -> Result<bool, ProviderFailure> {
        DockerFoundationProvider::fresh_resources_absent(self, project, environment)
    }
    fn invoke(
        &mut self,
        request: ProviderRequest<DockerFoundationRequest>,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, ProviderFailure> {
        Provider::invoke(self, request)
    }

    fn restore_environment_ssh(
        &mut self,
        resources: &DockerResourceSet,
        process: &AppServerProcess,
        readiness: &DockerEnvironmentReadinessRegistration,
        environment_generation: u64,
    ) -> Result<DockerDesktopSshReady, ProviderFailure> {
        DockerFoundationProvider::restore_environment_ssh(
            self,
            resources,
            process,
            readiness
                .desktop_authorized_public_key
                .as_deref()
                .map(str::as_bytes),
            readiness
                .radio_authorized_public_key
                .as_deref()
                .map(str::as_bytes),
            environment_generation,
            readiness
                .ssh_host_public_key
                .as_deref()
                .ok_or(ProviderFailure {
                    retryable: false,
                    may_have_mutated: false,
                })?,
        )
    }
}

/// Docker realization of the provider-neutral RuntimeBackend port. Only the
/// closed lifecycle variants below can reach Docker.
struct DockerRuntimeBackend {
    store: DockerBackendStore,
    state: DockerRuntimeBackendState,
    provider: Box<dyn DockerLifecycle>,
}

impl DockerRuntimeBackend {
    /// Open the backend inside the controller container. Resource ownership is
    /// still bound to the exact logical host target, while Docker commands use
    /// the mounted engine socket's local `default` context.
    fn open_mounted_engine(
        root: impl Into<PathBuf>,
        target: DockerTarget,
    ) -> Result<Self, HostControlError> {
        let (store, state) = DockerBackendStore::open(root, target.clone())?;
        Ok(Self {
            store,
            state,
            provider: Box::new(DockerFoundationProvider::new_for_mounted_engine(target)),
        })
    }

    #[cfg(test)]
    fn open_with_provider(
        root: impl Into<PathBuf>,
        target: DockerTarget,
        provider: Box<dyn DockerLifecycle>,
    ) -> Result<Self, HostControlError> {
        let (store, state) = DockerBackendStore::open(root, target)?;
        Ok(Self {
            store,
            state,
            provider,
        })
    }

    fn validate_import(
        &self,
        profile: &RegisteredEnvironmentProfile,
        realization: &DockerRuntimeRealization,
        environment_generation: u64,
        readiness: &DockerEnvironmentReadinessRegistration,
        resources: &DockerResourceSet,
    ) -> Result<(), HostControlError> {
        realization.validate_for(profile, &self.state.target)?;
        readiness.validate_for_resources(resources)?;
        if environment_generation == 0
            || resources.owner_id != profile.project_id
            || resources.target_fingerprint != *self.state.target.fingerprint()
            || !realization.accepts_resources(resources)
        {
            return Err(HostControlError::invalid(
                "imported Docker environment is invalid or outside its profile",
            ));
        }
        Ok(())
    }

    pub fn import_environment(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
        environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        resources: DockerResourceSet,
    ) -> Result<RuntimeEnvironmentRecord, HostControlError> {
        self.validate_import(
            profile,
            &realization,
            environment_generation,
            &readiness,
            &resources,
        )?;
        if self.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "Docker import cannot race pending mutation",
            ));
        }
        let observed = self
            .effects()
            .inspect_import(&DockerFreshEnvironmentImport {
                profile: profile.clone(),
                realization: realization.clone(),
                environment_generation,
                readiness: readiness.clone(),
                resources: Box::new(resources),
            })?;
        self.commit_observed_environment(
            profile,
            realization,
            environment_generation,
            readiness,
            observed,
        )
    }

    /// Commit facts already observed by native import or the launch executor.
    /// This owner-only half performs no engine I/O.
    fn commit_observed_environment(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
        environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        observed: DockerResourceSet,
    ) -> Result<RuntimeEnvironmentRecord, HostControlError> {
        self.validate_import(
            profile,
            &realization,
            environment_generation,
            &readiness,
            &observed,
        )?;
        if self.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "Docker import cannot race pending mutation",
            ));
        }
        let digest = realization.digest()?;
        let app_server_process_generation = readiness.app_server_process_generation;
        if !self.state.realizations.contains_key(&digest)
            && self.state.realizations.len() >= MAX_REALIZATIONS
        {
            return Err(HostControlError::invalid(
                "Docker runtime realization registry is full",
            ));
        }
        if let Some(current) = self.state.environments.get(&observed.environment_id) {
            let exact_environment = current.environment_generation == environment_generation
                && current.readiness == readiness
                && require_exact_ownership(
                    &current.resources.container_ownership,
                    &observed.container_ownership,
                )
                .is_ok();
            let same_compute_profile_successor = self
                .state
                .realizations
                .get(&current.realization_digest)
                .is_some_and(|prior_realization| {
                    current.environment_generation <= environment_generation
                        && prior_realization
                            .profile_generation
                            .checked_add(1)
                            .is_some_and(|next| next == realization.profile_generation)
                        && prior_realization.accepts_resources(&observed)
                        && current.readiness.app_server_instance_id
                            == readiness.app_server_instance_id
                });
            let successor_environment = self
                .state
                .realizations
                .get(&current.realization_digest)
                .is_some_and(|prior_realization| {
                    current
                        .environment_generation
                        .checked_add(1)
                        .is_some_and(|next| next == environment_generation)
                        && current
                            .readiness
                            .app_server_process_generation
                            .checked_add(1)
                            .is_some_and(|next| next == readiness.app_server_process_generation)
                        && prior_realization
                            .profile_generation
                            .checked_add(1)
                            .is_some_and(|next| next == realization.profile_generation)
                        && current.readiness.app_server_instance_id
                            == readiness.app_server_instance_id
                        && current.readiness.ssh_host_public_key == readiness.ssh_host_public_key
                        && current.readiness.desktop_authorized_public_key
                            == readiness.desktop_authorized_public_key
                        && retained_resource_lineage_matches(&current.resources, &observed)
                });
            if !exact_environment && !same_compute_profile_successor && !successor_environment {
                return Err(HostControlError::invalid(
                    "imported Docker environment changes retained ownership",
                ));
            }
        } else if self.state.environments.len() >= MAX_ENVIRONMENTS {
            return Err(HostControlError::invalid(
                "Docker runtime environment registry is full",
            ));
        }
        let environment = DockerEnvironmentState {
            realization_digest: digest.clone(),
            environment_generation,
            readiness,
            pending_desktop_public_key: self
                .state
                .environments
                .get(&observed.environment_id)
                .and_then(|current| current.pending_desktop_public_key.clone()),
            applied: self
                .state
                .environments
                .get(&observed.environment_id)
                .and_then(|current| current.applied.as_ref())
                .filter(|applied| {
                    applied
                        .validate_for(&observed, &realization.plan_fingerprint)
                        .is_ok()
                })
                .cloned(),
            resources: observed,
            removed_resource_ids: BTreeSet::new(),
        };
        let previous_realization = self
            .state
            .environments
            .get(&environment.resources.environment_id)
            .map(|current| current.realization_digest.clone());
        let mut next = self.state.clone();
        next.realizations.insert(digest, realization);
        next.environments.insert(
            environment.resources.environment_id.clone(),
            environment.clone(),
        );
        if let Some(previous) = previous_realization
            && !next
                .environments
                .values()
                .any(|current| current.realization_digest == previous)
        {
            next.realizations.remove(&previous);
        }
        self.store.save(&next)?;
        self.state = next;
        let restart_supported =
            environment.resources.network_access != crate::DockerNetworkAccess::Isolated;
        Ok(RuntimeEnvironmentRecord {
            runtime_id: profile.runtime_id.clone(),
            project_id: profile.project_id.clone(),
            environment_id: environment.resources.environment_id,
            profile_id: profile.profile_id.clone(),
            profile_generation: profile.generation,
            environment_generation,
            app_server_process_generation,
            running: environment.resources.running,
            restart_supported,
            retained_workspace: true,
            retained_codex_home: true,
            ownership: environment.resources.container_ownership,
        })
    }

    fn environment_unregistration_fence(
        &self,
        environment_id: &Id,
    ) -> Result<Option<DockerControllerEnvironmentFence>, HostControlError> {
        let Some(environment) = self.state.environments.get(environment_id) else {
            return Ok(None);
        };
        let realization = self
            .state
            .realizations
            .get(&environment.realization_digest)
            .ok_or_else(|| {
                HostControlError::invalid("Docker environment realization is missing")
            })?;
        Ok(Some(DockerControllerEnvironmentFence {
            profile_id: realization.profile_id.clone(),
            profile_generation: realization.profile_generation,
            environment_generation: environment.environment_generation,
        }))
    }

    fn validate_environment_unregistration(
        &self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<(), HostControlError> {
        if profile_generation == 0 || environment_generation == 0 {
            return Err(HostControlError::invalid(
                "Docker environment unregistration generations are invalid",
            ));
        }
        if self.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "a Docker environment cannot be unregistered while a mutation is pending",
            ));
        }
        let Some(environment) = self.state.environments.get(environment_id) else {
            if self
                .state
                .realizations
                .values()
                .any(|realization| realization.profile_id == *profile_id)
            {
                return Err(HostControlError::invalid(
                    "Docker environment unregistration profile is still registered",
                ));
            }
            return Ok(());
        };
        let realization = self
            .state
            .realizations
            .get(&environment.realization_digest)
            .ok_or_else(|| {
                HostControlError::invalid("Docker environment realization is missing")
            })?;
        if realization.runtime_id != *runtime_id
            || realization.project_id != *project_id
            || realization.profile_id != *profile_id
            || realization.profile_generation != profile_generation
            || environment.environment_generation != environment_generation
            || environment.resources.environment_id != *environment_id
            || environment.resources.owner_id != *project_id
        {
            return Err(HostControlError::invalid(
                "Docker environment unregistration does not match its registration",
            ));
        }
        Ok(())
    }

    fn unregister_environment(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<bool, HostControlError> {
        self.validate_environment_unregistration(
            runtime_id,
            project_id,
            environment_id,
            profile_id,
            profile_generation,
            environment_generation,
        )?;
        let Some(environment) = self.state.environments.get(environment_id) else {
            return Ok(false);
        };
        let realization_digest = environment.realization_digest.clone();
        let mut next = self.state.clone();
        next.environments.remove(environment_id);
        if !next
            .environments
            .values()
            .any(|current| current.realization_digest == realization_digest)
        {
            next.realizations.remove(&realization_digest);
        }
        self.store.save(&next)?;
        self.state = next;
        Ok(true)
    }

    fn realization(
        &self,
        profile: &RegisteredEnvironmentProfile,
    ) -> Result<DockerRuntimeRealization, RuntimeBackendFailure> {
        let realization = self
            .state
            .realizations
            .get(&profile.realization_digest)
            .cloned()
            .ok_or_else(definitive_failure)?;
        realization
            .validate_for(profile, &self.state.target)
            .map_err(|_| definitive_failure())?;
        Ok(realization)
    }

    fn prepare_retained_execution(
        &self,
        core: RuntimeRetainedExecution,
    ) -> Result<DockerRetainedExecution, HostControlError> {
        self.store.ensure_writable()?;
        let environment = self
            .state
            .environments
            .get(&core.request.environment_id)
            .ok_or_else(HostControlError::partial_state)?
            .clone();
        let realization = self
            .realization(&core.profile)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let pending = self.state.pending.clone();
        let completed = core.request.operation == RuntimeControllerOperation::RestartEnvironment
            && pending.is_none()
            && core.environment.environment_generation.checked_add(1)
                == Some(environment.environment_generation);
        if environment.realization_digest != core.profile.realization_digest
            || environment.resources.container_ownership != core.environment.ownership
            || !realization.accepts_resources(&environment.resources)
            || (!completed
                && environment.environment_generation != core.environment.environment_generation)
            || pending
                .as_ref()
                .is_some_and(|pending| pending.request != core.request)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(DockerRetainedExecution {
            core,
            environment,
            realization,
            pending,
            completed,
        })
    }

    fn clear_pending(&mut self) -> Result<(), RuntimeBackendFailure> {
        let mut next = self.state.clone();
        next.pending = None;
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(())
    }

    /// The synchronous adapter and lifecycle worker execute the same immutable
    /// work and commit the same checkpoints. Only their scheduling differs.
    fn execute_retained(
        &mut self,
        core: RuntimeRetainedExecution,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        let job = self
            .prepare_retained_execution(core)
            .map_err(|_| definitive_failure())?;
        let store = &self.store;
        let state = &mut self.state;
        let result = RetainedDockerEffects {
            provider: self.provider.as_mut(),
        }
        .execute(&job, |checkpoint| {
            store
                .commit_retained_checkpoint(state, &job, checkpoint)
                .map_err(|_| uncertain_failure())
        });
        if result
            .as_ref()
            .is_err_and(|failure| !failure.may_have_mutated)
            && self
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.request == job.core.request)
        {
            self.clear_pending()?;
        }
        result
    }

    fn effects(&mut self) -> RetainedDockerEffects<'_> {
        RetainedDockerEffects {
            provider: self.provider.as_mut(),
        }
    }
}

/// Shared retained lifecycle effects. Persistence stays with the caller through
/// acknowledged checkpoints; this executor has no mutable store handle.
struct RetainedDockerEffects<'a> {
    provider: &'a mut dyn DockerLifecycle,
}

impl RetainedDockerEffects<'_> {
    fn prepare_restart(
        &mut self,
        request: &RuntimeControllerRequest,
        environment: &DockerEnvironmentState,
        profile: &RegisteredEnvironmentProfile,
    ) -> Result<PendingDockerMutation, RuntimeBackendFailure> {
        // A retained strong-network environment can restart only after the
        // native host has freshly admitted its policy and services. This
        // closed Controller has no such authority, so reject before stopping
        // or otherwise mutating the registered container.
        if environment.resources.network_access == crate::DockerNetworkAccess::Isolated {
            return Err(definitive_failure());
        }
        let recovery_only = is_service_recovery(request);
        let prior = if recovery_only {
            let resources = self.inspect(request, environment.resources.clone())?;
            if !resources.running
                || self
                    .inspect_registered_app_server(
                        request,
                        &resources,
                        &environment.readiness,
                        environment.readiness.app_server_process_generation,
                    )?
                    .is_some()
            {
                return Err(definitive_failure());
            }
            resources
        } else {
            environment.resources.clone()
        };
        let target_app_server_process_generation = environment
            .readiness
            .app_server_process_generation
            .checked_add(1)
            .ok_or_else(definitive_failure)?;
        let target_environment_generation = environment
            .environment_generation
            .checked_add(1)
            .ok_or_else(definitive_failure)?;
        Ok(PendingDockerMutation {
            request: request.clone(),
            realization_digest: profile.realization_digest.clone(),
            environment_generation: target_environment_generation,
            target_app_server_process_generation,
            resources: recovery_only.then(|| prior.clone()),
            prior,
            recovery_only,
        })
    }

    fn provider_request(
        &mut self,
        request: &RuntimeControllerRequest,
        payload: DockerFoundationRequest,
    ) -> Result<DockerFoundationResponse, RuntimeBackendFailure> {
        let digest = request.digest().map_err(|_| definitive_failure())?;
        let operation_id = Id::new(format!(
            "docker-rtc-{}",
            &digest.as_str().trim_start_matches("sha256:")[..24]
        ))
        .map_err(|_| definitive_failure())?;
        let response = self
            .provider
            .invoke(ProviderRequest {
                operation_id,
                idempotency_key: request.idempotency_key.clone(),
                intent_digest: digest,
                payload,
            })
            .map_err(|failure| RuntimeBackendFailure {
                retryable: failure.retryable,
                may_have_mutated: failure.may_have_mutated,
            })?;
        match response.status {
            ProviderStatus::Succeeded => Ok(response.payload),
            ProviderStatus::Partial => Err(uncertain_failure()),
            ProviderStatus::Failed | ProviderStatus::Unsupported => Err(definitive_failure()),
        }
    }

    fn inspect(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: DockerResourceSet,
    ) -> Result<DockerResourceSet, RuntimeBackendFailure> {
        match self.provider_request(request, DockerFoundationRequest::Inspect(resources))? {
            DockerFoundationResponse::Workspace(resources) => Ok(*resources),
            _ => Err(definitive_failure()),
        }
    }

    fn stop(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: DockerResourceSet,
    ) -> Result<DockerResourceSet, RuntimeBackendFailure> {
        match self.provider_request(request, DockerFoundationRequest::Stop(resources))? {
            DockerFoundationResponse::Workspace(resources) if !resources.running => Ok(*resources),
            _ => Err(uncertain_failure()),
        }
    }

    fn start(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: DockerResourceSet,
    ) -> Result<DockerResourceSet, RuntimeBackendFailure> {
        match self.provider_request(request, DockerFoundationRequest::Start(resources))? {
            DockerFoundationResponse::Workspace(resources) if resources.running => Ok(*resources),
            _ => Err(uncertain_failure()),
        }
    }

    fn inspect_registered_app_server(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: &DockerResourceSet,
        readiness: &DockerEnvironmentReadinessRegistration,
        process_generation: u64,
    ) -> Result<Option<AppServerProcess>, RuntimeBackendFailure> {
        let app_server_request = readiness
            .app_server_request(resources.clone(), process_generation)
            .map_err(|_| definitive_failure())?;
        match self.provider_request(
            request,
            DockerFoundationRequest::InspectAppServer(app_server_request),
        )? {
            DockerFoundationResponse::AppServer(process)
                if readiness.matches_process_identity(resources, &process, process_generation) =>
            {
                Ok(process.running.then_some(process))
            }
            _ => Err(definitive_failure()),
        }
    }

    fn discover_registered_app_server(
        &mut self,
        resources: &DockerResourceSet,
        readiness: &DockerEnvironmentReadinessRegistration,
    ) -> Result<Option<AppServerProcess>, RuntimeBackendFailure> {
        let process = self
            .provider
            .discover_app_server(
                resources,
                &readiness.app_server_instance_id,
                &readiness.app_server_runtime_digest,
            )
            .map_err(|failure| RuntimeBackendFailure {
                retryable: failure.retryable,
                may_have_mutated: failure.may_have_mutated,
            })?;
        if process.as_ref().is_some_and(|process| {
            process.process_generation == 0
                || !readiness.matches_process(resources, process, process.process_generation)
        }) {
            return Err(definitive_failure());
        }
        Ok(process)
    }

    fn restore_registered_readiness(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: &DockerResourceSet,
        readiness: &DockerEnvironmentReadinessRegistration,
        environment_generation: u64,
        process_generation: u64,
    ) -> Result<DockerEnvironmentReadinessRegistration, RuntimeBackendFailure> {
        readiness
            .validate_for_resources(resources)
            .map_err(|_| definitive_failure())?;
        let process = match self.inspect_registered_app_server(
            request,
            resources,
            readiness,
            process_generation,
        )? {
            Some(process) => process,
            None => {
                let app_server_request = readiness
                    .app_server_request(resources.clone(), process_generation)
                    .map_err(|_| definitive_failure())?;
                match self.provider_request(
                    request,
                    DockerFoundationRequest::StartAppServer(app_server_request),
                )? {
                    DockerFoundationResponse::AppServer(process)
                        if readiness.matches_process(resources, &process, process_generation) =>
                    {
                        process
                    }
                    _ => return Err(uncertain_failure()),
                }
            }
        };
        if readiness.ssh_endpoint.is_none() {
            let mut restored = readiness.clone();
            restored.app_server_process_generation = process.process_generation;
            restored
                .validate_for_resources(resources)
                .map_err(|_| uncertain_failure())?;
            return Ok(restored);
        }
        let ssh = self
            .provider
            .restore_environment_ssh(resources, &process, readiness, environment_generation)
            .map_err(|_| uncertain_failure())?;
        readiness
            .restored(resources, process.process_generation, &ssh)
            .map_err(|_| uncertain_failure())
    }

    /// Resume one retained restart from its recorded checkpoint. The caller
    /// persists each checkpoint before the next effect; this executor has no
    /// Controller/backend store handle and never consults host configuration.
    fn resume_restart(
        &mut self,
        mut pending: PendingDockerMutation,
        realization: &DockerRuntimeRealization,
        readiness: &DockerEnvironmentReadinessRegistration,
        mut checkpoint: impl FnMut(PendingDockerMutation) -> Result<(), RuntimeBackendFailure>,
    ) -> Result<(DockerResourceSet, DockerEnvironmentReadinessRegistration), RuntimeBackendFailure>
    {
        let resources = if let Some(resources) = pending.resources.clone() {
            self.inspect(&pending.request, resources)?
        } else {
            if pending.recovery_only {
                return Err(definitive_failure());
            }
            let mut resources = self.inspect(&pending.request, pending.prior.clone())?;
            if resources.environment_id != pending.request.environment_id
                || resources.owner_id != realization.project_id
                || resources.creation_nonce != pending.prior.creation_nonce
                || !realization.accepts_resources(&resources)
            {
                return Err(definitive_failure());
            }
            if resources.running {
                resources = self.stop(&pending.request, resources)?;
            }
            pending.resources = Some(resources.clone());
            checkpoint(pending.clone())?;
            resources
        };
        let resources = if resources.running {
            resources
        } else {
            if pending.recovery_only {
                return Err(definitive_failure());
            }
            self.start(&pending.request, resources)
                .map_err(|_| uncertain_failure())?
        };
        if pending.resources.as_ref() != Some(&resources) {
            pending.resources = Some(resources.clone());
            checkpoint(pending.clone())?;
        }
        let readiness = self
            .restore_registered_readiness(
                &pending.request,
                &resources,
                readiness,
                pending.environment_generation,
                pending.target_app_server_process_generation,
            )
            .map_err(|_| uncertain_failure())?;
        Ok((resources, readiness))
    }
}

impl RuntimeBackend for DockerRuntimeBackend {
    fn registered_resource_set_fingerprint(
        &self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
    ) -> Result<Digest, RuntimeBackendFailure> {
        let realization = self.realization(profile)?;
        let environment = self
            .state
            .environments
            .get(&recorded.environment_id)
            .ok_or_else(definitive_failure)?;
        if environment.environment_generation != recorded.environment_generation
            || environment.realization_digest != profile.realization_digest
            || !realization.accepts_resources(&environment.resources)
        {
            return Err(definitive_failure());
        }
        Ok(realization.resource_set_fingerprint)
    }

    fn observe(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        environment_id: &Id,
        recorded: Option<&RuntimeEnvironmentRecord>,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.realization(profile)?;
        if let Some(pending) = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.request.environment_id == *environment_id)
        {
            return self.execute_retained(RuntimeRetainedExecution {
                request: pending.request.clone(),
                profile: profile.clone(),
                environment: recorded.cloned().ok_or_else(definitive_failure)?,
            });
        }
        let Some(environment) = self.state.environments.get(environment_id).cloned() else {
            return if recorded.is_none() {
                Ok(RuntimeEnvironmentObservation::Absent)
            } else {
                Err(definitive_failure())
            };
        };
        let request = observation_request(profile, environment_id)?;
        let Some(observed) = self.effects().observe_environment(&request, environment)? else {
            return Ok(RuntimeEnvironmentObservation::Absent);
        };
        let app_server_process_generation =
            observed.environment.readiness.app_server_process_generation;
        let observation = observation(&observed.environment, app_server_process_generation);
        let mut next = self.state.clone();
        next.environments
            .insert(environment_id.clone(), observed.environment);
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(observation)
    }

    fn stop_retained(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.execute_retained(RuntimeRetainedExecution {
            request: request.clone(),
            profile: profile.clone(),
            environment: recorded.clone(),
        })
    }

    fn restart(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.execute_retained(RuntimeRetainedExecution {
            request: request.clone(),
            profile: profile.clone(),
            environment: recorded.clone(),
        })
    }
}

/// Immutable retained work; only the owner holds Controller/backend stores.
#[derive(Clone)]
pub struct DockerRetainedExecution {
    pub core: RuntimeRetainedExecution,
    environment: DockerEnvironmentState,
    realization: DockerRuntimeRealization,
    pending: Option<PendingDockerMutation>,
    completed: bool,
}

#[derive(Clone)]
pub struct DockerRetainedCheckpoint(RetainedCheckpoint);

/// Read-only recovery result; only the Controller owner can publish it or
/// admit the existing service-repair operation.
pub struct DockerServiceObservation {
    environment: DockerEnvironmentState,
    needs_recovery: bool,
}

/// One read-only native completion check, bound to its request and engine.
/// It carries no store handle and is never accepted from the admin wire.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DockerAbsenceCheck {
    request_digest: Digest,
    target_fingerprint: Digest,
    project_id: Id,
    environment_id: Id,
}

impl DockerAbsenceCheck {
    fn inspect(&self, provider: &mut dyn DockerLifecycle) -> Result<bool, RuntimeBackendFailure> {
        provider
            .fresh_resources_absent(&self.project_id, &self.environment_id)
            .map_err(|failure| RuntimeBackendFailure {
                retryable: failure.retryable,
                may_have_mutated: failure.may_have_mutated,
            })
    }
}

#[derive(Clone)]
enum RetainedCheckpoint {
    Restart(Box<PendingDockerMutation>),
    Complete(Box<DockerEnvironmentState>),
}

impl DockerFoundationProvider {
    pub fn attach_runtime_client(
        &mut self,
        job: &DockerRetainedExecution,
    ) -> Result<DockerRuntimeClientConnection, HostControlError> {
        let public_key = job
            .environment
            .pending_desktop_public_key
            .as_ref()
            .ok_or_else(HostControlError::partial_state)?;
        let resources = RetainedDockerEffects { provider: self }
            .inspect(&job.core.request, job.environment.resources.clone())
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        if !resources.running || !job.realization.accepts_resources(&resources) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let runtime = crate::inspect_codex_for_launch(self, &resources)?;
        let process = self
            .discover_app_server(
                &resources,
                &job.environment.readiness.app_server_instance_id,
                &runtime.runtime_digest,
            )
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
            .ok_or_else(HostControlError::partial_state)?;
        let readiness = &job.environment.readiness;
        let radio_key = readiness
            .radio_authorized_public_key
            .as_ref()
            .map(|key| key.as_bytes());
        let ssh = if let Some(host_key) = &readiness.ssh_host_public_key {
            self.restore_environment_ssh(
                &resources,
                &process,
                Some(public_key.as_bytes()),
                radio_key,
                job.environment.environment_generation,
                host_key,
            )
        } else {
            self.start_environment_ssh(
                &resources,
                &process,
                public_key.as_bytes(),
                radio_key.map(|key| (key, job.environment.environment_generation)),
            )
        }
        .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        Ok(DockerRuntimeClientConnection {
            runtime_id: job.core.profile.runtime_id.clone(),
            environment_generation: job.environment.environment_generation,
            plan_fingerprint: job.realization.plan_fingerprint.clone(),
            public_key: public_key.clone(),
            resources,
            runtime,
            process,
            ssh,
        })
    }

    pub fn inspect_native_absence(
        &mut self,
        check: &DockerAbsenceCheck,
    ) -> Result<bool, RuntimeBackendFailure> {
        if self.target().fingerprint() != &check.target_fingerprint {
            return Err(definitive_failure());
        }
        check.inspect(self)
    }

    pub fn inspect_environment_import(
        &mut self,
        import: &DockerFreshEnvironmentImport,
    ) -> Result<DockerResourceSet, HostControlError> {
        RetainedDockerEffects { provider: self }.inspect_import(import)
    }

    pub fn observe_runtime_environment(
        &mut self,
        job: &DockerRetainedExecution,
    ) -> Result<Option<DockerServiceObservation>, RuntimeBackendFailure> {
        RetainedDockerEffects { provider: self }
            .observe_environment(&job.core.request, job.environment.clone())
    }

    pub fn inspect_runtime_services(
        &mut self,
        job: &DockerRetainedExecution,
    ) -> Result<DockerServiceObservation, RuntimeBackendFailure> {
        RetainedDockerEffects { provider: self }.inspect_services(job)
    }

    pub fn execute_retained_runtime(
        &mut self,
        job: &DockerRetainedExecution,
        checkpoint: impl FnMut(DockerRetainedCheckpoint) -> Result<(), RuntimeBackendFailure>,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        RetainedDockerEffects { provider: self }.execute(job, checkpoint)
    }
}

impl RetainedDockerEffects<'_> {
    fn inspect_import(
        &mut self,
        import: &DockerFreshEnvironmentImport,
    ) -> Result<DockerResourceSet, HostControlError> {
        let request = observation_request(&import.profile, &import.resources.environment_id)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        let observed = self
            .inspect(&request, *import.resources.clone())
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        if observed.owner_id != import.profile.project_id
            || observed.target_fingerprint != import.realization.target_fingerprint
            || !import.realization.accepts_resources(&observed)
        {
            return Err(HostControlError::invalid(
                "Docker environment observation does not match its registration",
            ));
        }
        import.readiness.validate_for_resources(&observed)?;
        if observed.running {
            self.inspect_registered_app_server(
                &request,
                &observed,
                &import.readiness,
                import.readiness.app_server_process_generation,
            )
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
            .ok_or_else(|| {
                HostControlError::invalid(
                    "running Docker registration lacks its exact app-server readiness",
                )
            })?;
        }
        Ok(observed)
    }

    fn observe_environment(
        &mut self,
        request: &RuntimeControllerRequest,
        mut environment: DockerEnvironmentState,
    ) -> Result<Option<DockerServiceObservation>, RuntimeBackendFailure> {
        if !environment.removed_resource_ids.is_empty() {
            environment.resources = self
                .provider
                .observe_cleanup_resources(&environment.resources)
                .map_err(|failure| RuntimeBackendFailure {
                    retryable: failure.retryable,
                    may_have_mutated: failure.may_have_mutated,
                })?;
            if environment.resources.running
                || environment
                    .resources
                    .private_engine
                    .as_ref()
                    .is_some_and(|engine| engine.running)
            {
                return Err(definitive_failure());
            }
            return Ok(Some(DockerServiceObservation {
                environment,
                needs_recovery: false,
            }));
        }
        environment.resources = match self.inspect(request, environment.resources.clone()) {
            Ok(resources) => resources,
            Err(failure) if !failure.may_have_mutated => {
                // Preserve the retained observation contract for incomplete
                // resources: only exact cleanup inspection can prove absence.
                let remaining = self
                    .provider
                    .observe_cleanup_resources(&environment.resources)
                    .map_err(|failure| RuntimeBackendFailure {
                        retryable: failure.retryable,
                        may_have_mutated: failure.may_have_mutated,
                    })?;
                if !remaining.running
                    && remaining
                        .private_engine
                        .as_ref()
                        .is_none_or(|engine| !engine.running)
                {
                    return Ok(None);
                }
                return Err(failure);
            }
            Err(failure) => return Err(failure),
        };
        self.discover_services(environment).map(Some)
    }

    fn inspect_services(
        &mut self,
        job: &DockerRetainedExecution,
    ) -> Result<DockerServiceObservation, RuntimeBackendFailure> {
        if !job.environment.removed_resource_ids.is_empty() {
            return self
                .observe_environment(&job.core.request, job.environment.clone())?
                .ok_or_else(definitive_failure);
        }
        let mut environment = job.environment.clone();
        environment.resources = self.inspect(&job.core.request, environment.resources)?;
        if !job.realization.accepts_resources(&environment.resources) {
            return Err(definitive_failure());
        }
        self.discover_services(environment)
    }

    fn discover_services(
        &mut self,
        mut environment: DockerEnvironmentState,
    ) -> Result<DockerServiceObservation, RuntimeBackendFailure> {
        let process = if environment.resources.running {
            self.discover_registered_app_server(&environment.resources, &environment.readiness)?
        } else {
            None
        };
        let needs_recovery = environment.resources.running && process.is_none();
        if let Some(process) = process {
            environment.readiness.app_server_process_generation = process.process_generation;
        }
        Ok(DockerServiceObservation {
            environment,
            needs_recovery,
        })
    }

    fn execute(
        &mut self,
        job: &DockerRetainedExecution,
        mut checkpoint: impl FnMut(DockerRetainedCheckpoint) -> Result<(), RuntimeBackendFailure>,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        if job.completed {
            return Ok(observation(
                &job.environment,
                job.environment.readiness.app_server_process_generation,
            ));
        }
        let mut environment = job.environment.clone();
        match job.core.request.operation {
            RuntimeControllerOperation::StopEnvironment => {
                environment.resources = self.stop(&job.core.request, environment.resources)?;
            }
            RuntimeControllerOperation::RestartEnvironment => {
                let pending = if let Some(pending) = &job.pending {
                    pending.clone()
                } else {
                    let pending =
                        self.prepare_restart(&job.core.request, &environment, &job.core.profile)?;
                    checkpoint(DockerRetainedCheckpoint(RetainedCheckpoint::Restart(
                        Box::new(pending.clone()),
                    )))?;
                    pending
                };
                let generation = pending.environment_generation;
                let (resources, readiness) = self.resume_restart(
                    pending,
                    &job.realization,
                    &environment.readiness,
                    |pending| {
                        checkpoint(DockerRetainedCheckpoint(RetainedCheckpoint::Restart(
                            Box::new(pending),
                        )))
                    },
                )?;
                environment.resources = resources;
                environment.readiness = readiness;
                environment.environment_generation = generation;
            }
            _ => return Err(definitive_failure()),
        }
        let observed = observation(
            &environment,
            environment.readiness.app_server_process_generation,
        );
        checkpoint(DockerRetainedCheckpoint(RetainedCheckpoint::Complete(
            Box::new(environment),
        )))
        .map_err(|_| uncertain_failure())?;
        Ok(observed)
    }
}

/// Closed Docker lifecycle service used by the controller executable.
pub struct DockerRuntimeControllerService {
    controller: RuntimeController,
    backend: DockerRuntimeBackend,
}

impl DockerRuntimeControllerService {
    /// Read the owner's existing cleanup inventory without provider effects.
    pub fn preview_runtime_removal(
        &self,
        operation: spacesuit_core::operations::DestructiveOperation,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        scopes: Vec<spacesuit_core::operations::DurabilityScope>,
    ) -> Result<DockerControllerAdminResponse, HostControlError> {
        use spacesuit_core::operations::{
            DestructiveOperation, DestructivePreview, DurabilityScope, OperationScope,
            ResourceActivity,
        };
        if scopes.is_empty()
            || scopes.len() > 13
            || (operation == DestructiveOperation::Remove
                && scopes.iter().any(|scope| {
                    !matches!(
                        scope,
                        DurabilityScope::Compute
                            | DurabilityScope::Workspace
                            | DurabilityScope::CodexSession
                            | DurabilityScope::Engine
                    )
                }))
        {
            return Err(HostControlError::destructive_refused());
        }
        let unfinished =
            self.controller
                .unfinished_runtime_launch(runtime_id, project_id, environment_id);
        let launch_operation = unfinished.map(|receipt| receipt.operation_id.clone());
        let (fence, plan, mut observations) = if let Some(launch) = unfinished {
            let checkpoint = self.backend.state.launches.get(&launch.operation_id);
            let resources = checkpoint.and_then(DockerRuntimeLaunchCheckpoint::resources);
            (
                None,
                checkpoint.map(|value| value.plan_fingerprint.clone()),
                resources
                    .map(crate::lifecycle::resource_observations)
                    .transpose()?
                    .unwrap_or_default(),
            )
        } else if let Some((receipt, _)) =
            self.controller.completed_runtime_deletion(environment_id)
        {
            if &receipt.runtime_id != runtime_id || receipt.project_id.as_ref() != Some(project_id)
            {
                return Err(HostControlError::destructive_refused());
            }
            (None, None, Vec::new())
        } else {
            if !self.controller.runtime_manages_environment(environment_id) {
                return Err(HostControlError::destructive_refused());
            }
            let environment = self
                .controller
                .environment(environment_id)
                .ok_or_else(HostControlError::partial_state)?;
            let profile = self
                .controller
                .profile(&environment.profile_id)
                .ok_or_else(HostControlError::partial_state)?;
            if &profile.runtime_id != runtime_id || &profile.project_id != project_id {
                return Err(HostControlError::destructive_refused());
            }
            let owned = self
                .backend
                .state
                .environments
                .get(environment_id)
                .ok_or_else(HostControlError::partial_state)?;
            let realization = self
                .backend
                .realization(profile)
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
            if !realization.accepts_resources(&owned.resources)
                || owned.environment_generation != environment.environment_generation
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            (
                Some(DockerControllerEnvironmentFence {
                    profile_id: profile.profile_id.clone(),
                    profile_generation: profile.generation,
                    environment_generation: environment.environment_generation,
                }),
                Some(realization.plan_fingerprint),
                crate::lifecycle::resource_observations(&owned.resources)?
                    .into_iter()
                    .filter(|resource| {
                        !owned
                            .removed_resource_ids
                            .contains(&resource.recorded_ownership.resource_id)
                    })
                    .collect(),
            )
        };
        for observation in &mut observations {
            observation.activity = ResourceActivity::Inactive;
        }
        let preview = DestructivePreview::new(
            operation,
            OperationScope::Environment {
                project_id: project_id.clone(),
                environment_id: environment_id.clone(),
            },
            (operation != DestructiveOperation::GarbageCollection)
                .then_some(plan)
                .flatten(),
            scopes,
            &observations,
        )?;
        let requested = observations
            .iter()
            .filter(|resource| preview.selected_scopes.contains(&resource.durability.scope))
            .count();
        if operation == DestructiveOperation::Remove
            && preview.selected_candidates().count() != requested
        {
            return Err(HostControlError::destructive_refused());
        }
        Ok(DockerControllerAdminResponse::RuntimeRemovalPreview {
            launch_operation,
            runtime_id: runtime_id.clone(),
            fence,
            preview: Box::new(preview),
        })
    }

    pub fn remove_runtime_components(
        &mut self,
        request: RuntimeControllerRequest,
        preview: spacesuit_core::operations::DestructivePreview,
    ) -> Result<
        (
            RuntimeControllerReceipt,
            Option<spacesuit_core::operations::DestructiveResult>,
        ),
        HostControlError,
    > {
        reject_service_recovery_key(&request.idempotency_key)?;
        self.backend.store.ensure_writable()?;
        if !self
            .controller
            .runtime_component_removal_recorded(&request, &preview)?
        {
            let project_id = request
                .project_id
                .as_ref()
                .ok_or_else(HostControlError::destructive_refused)?;
            let DockerControllerAdminResponse::RuntimeRemovalPreview {
                fence: Some(fence),
                preview: current,
                ..
            } = self.preview_runtime_removal(
                preview.operation,
                &request.runtime_id,
                project_id,
                &request.environment_id,
                preview.selected_scopes.clone(),
            )?
            else {
                return Err(HostControlError::destructive_refused());
            };
            if *current != preview
                || Some(fence.profile_generation) != request.profile_generation
                || Some(fence.environment_generation) != request.expected_environment_generation
                || preview.selected_candidates().next().is_none()
            {
                return Err(HostControlError::destructive_refused());
            }
            let resources = self
                .backend
                .state
                .environments
                .get(&request.environment_id)
                .ok_or_else(HostControlError::partial_state)?;
            RemoveWorkspaceRequest::new(
                resources.resources.clone(),
                preview.destructive_authorization_id.clone(),
                crate::lifecycle::docker_cleanup_scopes(&preview)?,
            )?;
        }
        let receipt = self.controller.admit_runtime_component_removal(
            request.clone(),
            preview.clone(),
            &mut self.backend,
        )?;
        let result = self
            .controller
            .runtime_component_removal_result(&request, &preview)?;
        Ok((receipt, result))
    }

    pub fn admit_retained_execution(
        &mut self,
        request: RuntimeControllerRequest,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        reject_service_recovery_key(&request.idempotency_key)?;
        self.backend.store.ensure_writable()?;
        self.controller
            .admit_retained_execution(request, &mut self.backend)
    }

    pub fn pending_retained_execution(
        &self,
    ) -> Result<Option<DockerRetainedExecution>, HostControlError> {
        self.backend.store.ensure_writable()?;
        self.controller
            .pending_retained_execution()?
            .map(|core| self.backend.prepare_retained_execution(core))
            .transpose()
    }

    pub fn commit_retained_checkpoint(
        &mut self,
        job: &DockerRetainedExecution,
        checkpoint: DockerRetainedCheckpoint,
    ) -> Result<(), HostControlError> {
        if self.controller.pending_retained_execution()?.as_ref() != Some(&job.core) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        self.backend
            .store
            .commit_retained_checkpoint(&mut self.backend.state, job, checkpoint)
    }

    pub fn complete_retained_execution(
        &mut self,
        job: &DockerRetainedExecution,
        result: Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if self.controller.pending_retained_execution()?.as_ref() != Some(&job.core) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Ok(observed) = &result {
            let current = self
                .backend
                .state
                .environments
                .get(&job.core.request.environment_id)
                .ok_or_else(HostControlError::partial_state)?;
            if self.backend.state.pending.is_some()
                || &observation(current, current.readiness.app_server_process_generation)
                    != observed
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        } else if result
            .as_ref()
            .is_err_and(|failure| !failure.may_have_mutated)
            && self
                .backend
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.request == job.core.request)
        {
            self.backend
                .clear_pending()
                .map_err(|_| HostControlError::partial_state())?;
        }
        self.controller
            .complete_retained_execution(&job.core, result)
    }

    pub fn next_runtime_delete_execution(
        &mut self,
    ) -> Result<Option<(RuntimeDeleteExecution, DockerResourceSet)>, HostControlError> {
        self.prune_completed_runtime_deletions()?;
        let Some(job) = self.controller.next_runtime_delete_execution()? else {
            return Ok(None);
        };
        let fingerprint = self
            .backend
            .registered_resource_set_fingerprint(&job.profile, &job.environment)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if fingerprint != job.resource_set_fingerprint {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let resources = self.backend.state.environments[&job.environment.environment_id]
            .resources
            .clone();
        Ok(Some((job, resources)))
    }

    pub fn commit_runtime_delete_event(
        &mut self,
        operation: &Id,
        append: RuntimeJournalAppend,
        now_ms: u64,
    ) -> Result<(), HostControlError> {
        append.commit_runtime_delete(&mut self.controller, operation, now_ms)
    }

    pub fn defer_runtime_delete(
        &mut self,
        operation: &Id,
        now_ms: u64,
    ) -> Result<(), HostControlError> {
        self.controller.defer_runtime_delete(operation, now_ms)
    }

    pub fn complete_runtime_delete(
        &mut self,
        job: &RuntimeDeleteExecution,
        receipt: &DockerCleanupReceipt,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let environment = self
            .backend
            .state
            .environments
            .get(&job.environment.environment_id)
            .ok_or_else(HostControlError::partial_state)?;
        let fingerprint = self
            .backend
            .registered_resource_set_fingerprint(&job.profile, &job.environment)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if fingerprint != job.resource_set_fingerprint {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let scopes = if let Some(preview) = &job.preview {
            crate::lifecycle::docker_cleanup_scopes(preview)?
        } else {
            let mut scopes = BTreeSet::from([
                DockerCleanupScope::Compute,
                DockerCleanupScope::Workspace,
                DockerCleanupScope::CodexSession,
            ]);
            if environment.resources.private_engine.is_some() {
                scopes.insert(DockerCleanupScope::Engine);
            }
            scopes
        };
        let authorization = job
            .preview
            .as_ref()
            .map_or(&job.request.idempotency_key, |preview| {
                &preview.destructive_authorization_id
            });
        let expected = RemoveWorkspaceRequest::new(
            environment.resources.clone(),
            authorization.clone(),
            scopes,
        )?;
        crate::lifecycle::validate_cleanup_receipt(&expected, receipt)?;
        let digest = Digest::of_json(
            &serde_json::to_value(receipt)
                .map_err(|_| HostControlError::provider_contract_mismatch())?,
        )
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if let Some(preview) = &job.preview {
            let selected = preview.selected_candidates().collect::<Vec<_>>();
            if selected.len() != receipt.removed_resources.len()
                || selected.iter().any(|candidate| {
                    !receipt.removed_resources.iter().any(|removed| {
                        require_exact_ownership(&candidate.ownership, removed).is_ok()
                    })
                })
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            let mut next = self.backend.state.clone();
            let environment = next
                .environments
                .get_mut(&job.environment.environment_id)
                .ok_or_else(HostControlError::partial_state)?;
            environment.resources.running = false;
            if let Some(engine) = &mut environment.resources.private_engine {
                engine.running = false;
            }
            environment.removed_resource_ids.extend(
                receipt
                    .removed_resources
                    .iter()
                    .map(|resource| resource.resource_id.clone()),
            );
            // Save the retained inventory before completing the owner's intent.
            // A crash replays the same removal against the immutable ledger.
            self.backend.store.save(&next)?;
            self.backend.state = next;
        }
        let completed = self.controller.complete_runtime_delete(job, &digest)?;
        self.prune_completed_runtime_deletions()?;
        Ok(completed)
    }

    /// Physical deletion is already durable in core. Finish only exact backend
    /// metadata after an interrupted commit; never re-run Docker removal here.
    fn prune_completed_runtime_deletions(&mut self) -> Result<(), HostControlError> {
        let mut next = self.backend.state.clone();
        for (id, environment) in &self.backend.state.environments {
            if !self
                .controller
                .runtime_launch_was_removed(id, &environment.resources.creation_nonce)
            {
                let Some((receipt, fingerprint)) = self.controller.completed_runtime_deletion(id)
                else {
                    continue;
                };
                let realization = self
                    .backend
                    .state
                    .realizations
                    .get(&environment.realization_digest)
                    .ok_or_else(HostControlError::partial_state)?;
                if self.controller.environment(id).is_some()
                    || receipt.runtime_id != realization.runtime_id
                    || receipt.project_id.as_ref() != Some(&realization.project_id)
                    || receipt.environment_generation != Some(environment.environment_generation)
                    || fingerprint
                        != &DockerRuntimeRealization::fingerprint_imported_resources(
                            &environment.resources,
                        )?
                    || self.backend.state.pending.is_some()
                {
                    return Err(HostControlError::provider_contract_mismatch());
                }
            } else if self.controller.environment(id).is_some()
                || self.backend.state.pending.is_some()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            next.environments.remove(id);
            next.launches
                .retain(|_, launch| &launch.environment_id != id);
            if !next
                .environments
                .values()
                .any(|other| other.realization_digest == environment.realization_digest)
            {
                next.realizations.remove(&environment.realization_digest);
            }
        }
        next.launches.retain(|_, checkpoint| {
            let nonce = checkpoint
                .prior
                .as_ref()
                .map_or(&checkpoint.operation_id, |prior| {
                    &prior.environment.resources.creation_nonce
                });
            !self
                .controller
                .runtime_launch_was_removed(&checkpoint.environment_id, nonce)
        });
        if next.environments.len() != self.backend.state.environments.len()
            || next.launches.len() != self.backend.state.launches.len()
        {
            self.backend.store.save(&next)?;
            self.backend.state = next;
        }
        Ok(())
    }

    pub fn next_project_input_cleanup(
        &self,
    ) -> Result<Option<PreparedProjectInputCleanup>, HostControlError> {
        self.controller.next_project_input_cleanup()
    }

    pub fn complete_project_input_cleanup(
        &mut self,
        cleanup: &PreparedProjectInputCleanup,
        result: Result<(), HostControlError>,
    ) -> Result<(), HostControlError> {
        self.controller
            .complete_project_input_cleanup(cleanup, result)
    }

    pub fn runtime_target(&self) -> &DockerTarget {
        &self.backend.state.target
    }

    pub fn runtime_launch_cancellation_requested(
        &self,
        operation: &Id,
        attempt: u32,
    ) -> Result<bool, RuntimeLaunchReason> {
        self.controller
            .runtime_launch_cancellation_requested(operation, attempt)
    }

    pub fn settle_runtime_launch_cancellation(
        &mut self,
        operation: &Id,
        attempt: u32,
        observed: RuntimeLaunchDisposition,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        let receipt = self
            .controller
            .settle_runtime_launch_cancellation(operation, attempt, observed)?;
        self.prune_completed_runtime_deletions()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        Ok(receipt)
    }

    pub fn fail_runtime_launch(
        &mut self,
        operation: &Id,
        attempt: u32,
        reason: RuntimeLaunchReason,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.controller
            .fail_runtime_launch(operation, attempt, reason)
    }

    /// Register executor-observed service facts and transfer the applied input
    /// reference. All engine observations happened on the worker; this method
    /// only commits the existing backend and Controller records.
    pub fn complete_runtime_launch(
        &mut self,
        operation: &Id,
        attempt: u32,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        let (execution, checkpoint) = self.runtime_launch_execution(operation, now_ms)?;
        if execution.receipt.attempt != attempt {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        if now_ms >= execution.deadline_ms {
            return Err(RuntimeLaunchReason::RuntimeUnavailable);
        }
        let mut checkpoint = checkpoint.ok_or(RuntimeLaunchReason::OperationConflict)?;
        let readiness = checkpoint
            .readiness
            .clone()
            .ok_or(RuntimeLaunchReason::OperationConflict)?;
        let resources = checkpoint
            .resources
            .clone()
            .ok_or(RuntimeLaunchReason::OperationConflict)?;
        let definition = execution
            .inputs
            .load_definition()
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
        let profile_identity = Digest::of_text(&format!(
            "spacesuit-runtime-profile/v1:{}:{}",
            resources.owner_id, resources.environment_id
        ));
        let profile_id = Id::new(format!(
            "runtime-profile-{}",
            &profile_identity.as_str()[7..31]
        ))
        .map_err(runtime_launch_effect_error)?;
        let retained = self
            .backend
            .state
            .environments
            .get(&resources.environment_id)
            .and_then(|environment| {
                self.backend
                    .state
                    .realizations
                    .get(&environment.realization_digest)
            });
        let generation = if let Some(prior) = &execution.prior_environment {
            if execution
                .request
                .reconfigure
                .as_ref()
                .is_some_and(|target| target.maintenance_only())
            {
                prior.profile_generation
            } else {
                prior
                    .profile_generation
                    .checked_add(1)
                    .ok_or(RuntimeLaunchReason::OperationConflict)?
            }
        } else {
            match retained {
                Some(realization) => realization.profile_generation,
                None => self
                    .controller
                    .next_profile_generation()
                    .map_err(runtime_launch_effect_error)?,
            }
        };
        let realization = DockerRuntimeRealization {
            contract_version: DOCKER_RUNTIME_REALIZATION_VERSION.into(),
            runtime_id: execution.request.runtime_id.clone(),
            project_id: execution.request.project_id.clone(),
            profile_id: profile_id.clone(),
            profile_generation: generation,
            target_fingerprint: resources.target_fingerprint.clone(),
            plan_fingerprint: checkpoint.plan_fingerprint.clone(),
            resource_set_fingerprint: DockerRuntimeRealization::fingerprint_imported_resources(
                &resources,
            )
            .map_err(runtime_launch_effect_error)?,
        };
        let profile = RegisteredEnvironmentProfile {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
            profile_id,
            runtime_id: realization.runtime_id.clone(),
            project_id: realization.project_id.clone(),
            generation,
            backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND)
                .map_err(runtime_launch_effect_error)?,
            realization_digest: realization.digest().map_err(runtime_launch_effect_error)?,
            project_quota: definition.project_quota,
        };
        let environment_generation = checkpoint.environment_generation()?;
        let environment =
            imported_environment_record(&profile, environment_generation, &readiness, &resources);
        self.controller
            .validate_imported_environment_registration(&profile, &environment)
            .map_err(runtime_launch_effect_error)?;
        let committed = self
            .backend
            .commit_observed_environment(
                &profile,
                realization,
                environment_generation,
                readiness,
                resources,
            )
            .map_err(runtime_launch_effect_error)?;
        if committed != environment {
            return Err(RuntimeLaunchReason::OwnershipMismatch);
        }
        self.controller
            .register_imported_environment(profile, environment)
            .map_err(runtime_launch_effect_error)?;
        checkpoint.completed = true;
        self.commit_runtime_launch_checkpoint(checkpoint, now_ms)
    }

    pub fn admit_runtime_launch(
        &mut self,
        request: CreateRuntimeRequest,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.controller.admit_runtime_launch(request, now_ms)
    }

    pub fn admit_native_runtime_launch(
        &mut self,
        request: RuntimeLaunchRequest,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.controller.admit_native_runtime_launch(request, now_ms)
    }

    pub fn native_runtime_launch_status(
        &self,
        request: &RuntimeOperationRequest,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        request.validate()?;
        if request.operation
            != spacesuit_core::runtime_control::RuntimeOperationKind::ObserveOperation
        {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        self.controller.native_runtime_launch_status(
            &request.runtime_id,
            &request.project_id,
            &request.operation_id,
            request.idempotency_key.clone(),
        )
    }

    pub fn describe_runtime_environment(
        &self,
        runtime: &Id,
        project: &Id,
        environment: &Id,
    ) -> Result<DockerRuntimeEnvironmentDescription, HostControlError> {
        if !self.controller.runtime_manages_environment(environment) {
            return Err(HostControlError::partial_state());
        }
        let recorded = self
            .controller
            .environment(environment)
            .filter(|record| &record.runtime_id == runtime && &record.project_id == project)
            .ok_or_else(HostControlError::partial_state)?;
        let owned = self
            .backend
            .state
            .environments
            .get(environment)
            .filter(|state| {
                state.resources.container_ownership == recorded.ownership
                    && state.environment_generation == recorded.environment_generation
            })
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let realization = self
            .backend
            .state
            .realizations
            .get(&owned.realization_digest)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        if !realization.accepts_resources(&owned.resources) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let definition = self
            .controller
            .applied_environment_definition(environment)?;
        let configuration = definition
            .configuration
            .into_document()
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        Ok(DockerRuntimeEnvironmentDescription {
            runtime_id: runtime.clone(),
            configuration_digest: configuration.configuration_digest().clone(),
            plan_fingerprint: realization.plan_fingerprint.clone(),
            resources: owned.resources.clone(),
        })
    }

    pub fn prepare_runtime_maintenance(
        &self,
        runtime: &Id,
        project: &Id,
        environment: &Id,
        request_key: Id,
        maintenance: RuntimeMaintenance,
    ) -> Result<
        (
            RuntimeLaunchRequest,
            spacesuit_core::runtime_control::PreparedProjectDefinition,
            Digest,
        ),
        RuntimeLaunchReason,
    > {
        let recorded = self
            .controller
            .environment(environment)
            .filter(|record| &record.runtime_id == runtime && &record.project_id == project)
            .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
        let backend = self
            .backend
            .state
            .environments
            .get(environment)
            .filter(|state| state.resources.container_ownership == recorded.ownership)
            .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
        let (publication, revision) = self
            .controller
            .applied_environment_publication(environment)
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
        let definition = self
            .controller
            .applied_environment_definition(environment)
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
        let plan = self
            .backend
            .state
            .realizations
            .get(&backend.realization_digest)
            .ok_or(RuntimeLaunchReason::OwnershipMismatch)?
            .plan_fingerprint
            .clone();
        let request = RuntimeLaunchRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
            operation: spacesuit_core::runtime_control::CreateRuntimeOperation::Create,
            runtime_id: runtime.clone(),
            project_id: project.clone(),
            definition_revision: revision,
            idempotency_key: request_key,
            source_ref: None,
            session_public_key: backend.readiness.radio_authorized_public_key.clone(),
            publication_id: Some(publication),
            reconfigure: Some(spacesuit_core::runtime_control::RuntimeReconfiguration {
                environment_id: environment.clone(),
                environment_instance_id: backend.resources.environment_instance_id.clone(),
                profile_generation: recorded.profile_generation,
                environment_generation: recorded.environment_generation,
                force_recreate: false,
                recreate: None,
                maintenance: Some(maintenance),
            }),
        };
        request.validate()?;
        Ok((request, definition, plan))
    }

    pub fn runtime_maintenance_result(
        &self,
        request: &RuntimeOperationRequest,
    ) -> Result<DockerRuntimeMaintenanceResult, RuntimeLaunchReason> {
        let receipt = self.native_runtime_launch_status(request)?;
        if receipt.stage != RuntimeLaunchStage::Completed {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        if let Some(result) = self
            .controller
            .runtime_recreation_result(&request.operation_id)
            .map_err(runtime_launch_effect_error)?
        {
            return Ok(DockerRuntimeMaintenanceResult::Recreate(result));
        }
        self.backend
            .state
            .launches
            .get(&request.operation_id)
            .and_then(|checkpoint| checkpoint.maintenance_result.clone())
            .ok_or(RuntimeLaunchReason::OperationConflict)
    }

    pub fn cancel_native_runtime_launch(
        &mut self,
        request: &RuntimeOperationRequest,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        request.validate()?;
        if request.operation
            != spacesuit_core::runtime_control::RuntimeOperationKind::CancelRuntimeEnvironment
        {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.controller.cancel_native_runtime_launch(
            &request.runtime_id,
            &request.project_id,
            &request.operation_id,
            request.idempotency_key.clone(),
        )
    }

    pub fn remove_native_runtime_launch(
        &mut self,
        runtime: &Id,
        project: &Id,
        operation: &Id,
        key: Id,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.controller
            .remove_native_runtime_launch(runtime, project, operation, key, now_ms)
    }

    pub fn retry_native_runtime_launch(
        &mut self,
        request: &RuntimeLaunchRetryRequest,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        request.validate()?;
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.controller.retry_native_runtime_launch(request, now_ms)
    }

    /// Reconcile the backend-first write before dispatching an immutable job.
    /// No Docker calls or input payload reads run on this owner path.
    pub fn next_runtime_launch_execution(
        &mut self,
        now_ms: u64,
    ) -> Result<
        Option<(
            RuntimeLaunchExecution,
            Option<DockerRuntimeLaunchCheckpoint>,
        )>,
        RuntimeLaunchReason,
    > {
        loop {
            let Some(execution) = self.controller.next_runtime_launch_execution()? else {
                return Ok(None);
            };
            if execution.receipt.cancellation_requested {
                // Cancellation observes what exists. Never complete readiness
                // or replay effects to recover an interrupted checkpoint here.
                let retained = self
                    .backend
                    .state
                    .launches
                    .get(&execution.receipt.operation_id)
                    .cloned();
                return Ok(Some((execution, retained)));
            }
            if let Some(checkpoint) = self
                .backend
                .state
                .launches
                .get(&execution.receipt.operation_id)
                && checkpoint.readiness.is_some()
                && (checkpoint.attempt == execution.receipt.attempt || checkpoint.completed)
            {
                self.backend
                    .store
                    .ensure_writable()
                    .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
                checkpoint.validate_for(&execution, &self.backend.state.target)?;
                let result = if checkpoint.completed {
                    self.controller.checkpoint_runtime_launch(
                        &execution.receipt.operation_id,
                        execution.receipt.attempt,
                        checkpoint.core_checkpoint()?,
                        now_ms,
                    )
                } else {
                    // Services were already observed and durably acknowledged.
                    // Finish only registration/receipt writes; never replay
                    // materialization or service startup to recover metadata.
                    self.complete_runtime_launch(
                        &execution.receipt.operation_id,
                        execution.receipt.attempt,
                        now_ms,
                    )
                };
                if let Err(reason) = result {
                    self.fail_runtime_launch(
                        &execution.receipt.operation_id,
                        execution.receipt.attempt,
                        reason,
                    )?;
                }
                continue;
            }
            match self.runtime_launch_execution(&execution.receipt.operation_id, now_ms) {
                Ok(job) => return Ok(Some(job)),
                Err(reason) => {
                    self.fail_runtime_launch(
                        &execution.receipt.operation_id,
                        execution.receipt.attempt,
                        reason,
                    )?;
                }
            }
        }
    }

    pub fn commit_runtime_launch_event(
        &mut self,
        operation: &Id,
        attempt: u32,
        append: RuntimeJournalAppend,
        now_ms: u64,
    ) -> Result<(), RuntimeLaunchReason> {
        if let Err(error) = self.backend.store.ensure_writable() {
            append.reject(error);
            return Err(RuntimeLaunchReason::RuntimeUnavailable);
        }
        append.commit_runtime(&mut self.controller, operation, attempt, now_ms)
    }

    pub fn runtime_launch_execution(
        &mut self,
        operation: &Id,
        now_ms: u64,
    ) -> Result<
        (
            RuntimeLaunchExecution,
            Option<DockerRuntimeLaunchCheckpoint>,
        ),
        RuntimeLaunchReason,
    > {
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        let execution = self.controller.runtime_launch_execution(operation)?;
        if execution.checkpoint.is_none()
            && !execution.effects_started
            && self
                .backend
                .state
                .launches
                .get(operation)
                .is_some_and(|checkpoint| checkpoint.attempt < execution.effect_attempt())
        {
            // Only confirmed absence advances the effect attempt. Discard the
            // superseded preparation checkpoint before accepting fresh inputs.
            let mut next = self.backend.state.clone();
            next.launches.remove(operation);
            self.backend
                .store
                .save(&next)
                .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
            self.backend.state = next;
        }
        let retained = self.backend.state.launches.get(operation).cloned();
        if let Some(checkpoint) = &retained {
            checkpoint.validate_for(&execution, &self.backend.state.target)?;
            self.controller.checkpoint_runtime_launch(
                operation,
                execution.receipt.attempt,
                checkpoint.core_checkpoint()?,
                now_ms,
            )?;
        } else if execution.checkpoint.is_some() {
            return Err(RuntimeLaunchReason::OwnershipMismatch);
        }
        Ok((
            self.controller.runtime_launch_execution(operation)?,
            retained,
        ))
    }

    pub fn runtime_launch_prior(
        &self,
        execution: &RuntimeLaunchExecution,
        retained: Option<&DockerRuntimeLaunchCheckpoint>,
    ) -> Result<Option<DockerRuntimeLaunchPrior>, RuntimeLaunchReason> {
        let Some(recorded) = &execution.prior_environment else {
            return Ok(None);
        };
        if let Some(prior) = retained.and_then(|checkpoint| checkpoint.prior.as_deref()) {
            return Ok(Some(prior.clone()));
        }
        let environment = self
            .backend
            .state
            .environments
            .get(&recorded.environment_id)
            .filter(|environment| {
                environment.environment_generation == recorded.environment_generation
                    && environment.resources.container_ownership == recorded.ownership
            })
            .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
        let prior = environment
            .applied
            .as_ref()
            .ok_or(RuntimeLaunchReason::InputUnavailable)?;
        let mut environment = environment.clone();
        // The frozen prior stores these facts directly below. Do not nest a
        // second copy inside its resource/readiness snapshot.
        environment.applied = None;
        Ok(Some(DockerRuntimeLaunchPrior {
            environment,
            plan_fingerprint: prior.plan_fingerprint.clone(),
            workspace: prior.workspace.clone(),
            source_digest: prior.source_digest.clone(),
            authentication_source_version: prior.authentication_source_version.clone(),
            files: prior.files.clone(),
            codex_runtime: prior.codex_runtime.clone(),
        }))
    }

    pub fn commit_runtime_launch_checkpoint(
        &mut self,
        checkpoint: DockerRuntimeLaunchCheckpoint,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.backend
            .store
            .ensure_writable()
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        let operation = &checkpoint.operation_id;
        let execution = self.controller.runtime_launch_execution(operation)?;
        checkpoint.validate_for(&execution, &self.backend.state.target)?;
        let core = checkpoint.core_checkpoint()?;
        self.controller.validate_runtime_launch_checkpoint(
            operation,
            execution.receipt.attempt,
            &core,
            now_ms,
        )?;
        match self.backend.state.launches.get(operation) {
            Some(prior) if !checkpoint.succeeds(prior) => {
                return Err(RuntimeLaunchReason::OperationConflict);
            }
            None if checkpoint.resources.is_some() => {
                return Err(RuntimeLaunchReason::OperationConflict);
            }
            _ => {}
        }
        if self.backend.state.launches.get(operation) != Some(&checkpoint) {
            let mut next = self.backend.state.clone();
            if checkpoint.completed {
                next.launches.retain(|id, prior| {
                    id == operation || prior.environment_id != checkpoint.environment_id
                });
                let environment = next
                    .environments
                    .get_mut(&checkpoint.environment_id)
                    .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
                environment.applied = Some(DockerRuntimeAppliedState {
                    plan_fingerprint: checkpoint.plan_fingerprint.clone(),
                    workspace: checkpoint.workspace.clone(),
                    source_digest: checkpoint.source_digest.clone(),
                    authentication_source_version: checkpoint.authentication_source_version.clone(),
                    files: checkpoint.files.clone(),
                    codex_runtime: checkpoint.codex_runtime.clone(),
                });
            }
            next.launches.insert(operation.clone(), checkpoint.clone());
            self.backend
                .store
                .save(&next)
                .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
            self.backend.state = next;
        }
        self.controller.checkpoint_runtime_launch(
            operation,
            execution.receipt.attempt,
            core,
            now_ms,
        )
    }

    pub fn project_status(
        &self,
        request: &ProjectStatusRequest,
    ) -> Result<ProjectStatus, HostControlError> {
        self.controller.project_status(request)
    }

    pub fn begin_project_publication(
        &mut self,
        request: BeginPublicationRequest,
    ) -> Result<PublicationReceipt, HostControlError> {
        self.controller.begin_project_publication(request)
    }

    pub fn write_project_publication(
        &mut self,
        request: &PublicationChunk,
    ) -> Result<PublicationReceipt, HostControlError> {
        self.controller.write_project_publication(request)
    }

    pub fn commit_project_publication(
        &mut self,
        request: &CommitPublicationRequest,
    ) -> Result<PublicationReceipt, HostControlError> {
        self.controller.commit_project_publication(request)
    }

    pub fn abort_project_publication(
        &mut self,
        request: &AbortPublicationRequest,
    ) -> Result<PublicationReceipt, HostControlError> {
        self.controller.abort_project_publication(request)
    }

    pub fn unregister_project(
        &mut self,
        request: &UnregisterProjectRequest,
    ) -> Result<ProjectUnregistrationReceipt, HostControlError> {
        self.controller.unregister_project(request)
    }

    pub fn open_mounted_engine(
        root: impl Into<PathBuf>,
        runtime_id: Id,
        quota: RuntimeControllerQuota,
        target: DockerTarget,
    ) -> Result<Self, HostControlError> {
        let root = root.into();
        ensure_private_directory(&root)?;
        let mut service = Self {
            controller: RuntimeController::open(root.join("controller"), runtime_id, quota)?,
            backend: DockerRuntimeBackend::open_mounted_engine(root.join("docker"), target)?,
        };
        service.prune_completed_runtime_deletions()?;
        Ok(service)
    }

    /// Reconcile locally owned runtime facts. Only this state owner allocates
    /// profile revisions; callers need no synchronized registration record.
    pub fn reconcile_environment(
        &mut self,
        plan_fingerprint: Digest,
        project_quota: RuntimeControllerQuota,
        environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        resources: DockerResourceSet,
    ) -> Result<RegisteredEnvironmentProfile, HostControlError> {
        let import = self.prepare_reconciled_environment(
            plan_fingerprint,
            project_quota,
            environment_generation,
            readiness,
            resources,
        )?;
        let profile = import.profile.clone();
        self.import_environment(
            import.profile,
            import.realization,
            import.environment_generation,
            import.readiness,
            *import.resources,
        )?;
        Ok(profile)
    }

    /// Allocate registration metadata on its existing owner. Engine readiness
    /// is observed separately; interrupted backend-first writes are recovered here.
    pub fn prepare_reconciled_environment(
        &mut self,
        plan_fingerprint: Digest,
        project_quota: RuntimeControllerQuota,
        mut environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        resources: DockerResourceSet,
    ) -> Result<DockerFreshEnvironmentImport, HostControlError> {
        let runtime_id = self.controller.capability_snapshot()?.runtime_id;
        let identity = Digest::of_text(&format!(
            "spacesuit-runtime-profile/v1:{}:{}",
            resources.owner_id, resources.environment_id,
        ));
        let profile_id = self
            .controller
            .environment(&resources.environment_id)
            .map(|environment| environment.profile_id.clone())
            .or_else(|| {
                self.backend
                    .state
                    .environments
                    .get(&resources.environment_id)
                    .and_then(|environment| {
                        self.backend
                            .state
                            .realizations
                            .get(&environment.realization_digest)
                    })
                    .map(|realization| realization.profile_id.clone())
            })
            .unwrap_or(Id::new(format!(
                "runtime-profile-{}",
                &identity.as_str()[7..31]
            ))?);
        let initial_generation = if self.controller.profile(&profile_id).is_some()
            || self
                .backend
                .state
                .environments
                .contains_key(&resources.environment_id)
        {
            1 // Existing or interrupted imports select their retained revision below.
        } else {
            self.controller.next_profile_generation()?
        };
        let mut realization = DockerRuntimeRealization {
            contract_version: DOCKER_RUNTIME_REALIZATION_VERSION.to_owned(),
            runtime_id: runtime_id.clone(),
            project_id: resources.owner_id.clone(),
            profile_id: profile_id.clone(),
            profile_generation: initial_generation,
            target_fingerprint: resources.target_fingerprint.clone(),
            plan_fingerprint,
            resource_set_fingerprint: DockerRuntimeRealization::fingerprint_imported_resources(
                &resources,
            )?,
        };
        let mut profile = RegisteredEnvironmentProfile {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            profile_id,
            runtime_id,
            project_id: resources.owner_id.clone(),
            generation: initial_generation,
            backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND)?,
            realization_digest: realization.digest()?,
            project_quota,
        };
        profile.validate()?;
        self.backend.validate_import(
            &profile,
            &realization,
            environment_generation,
            &readiness,
            &resources,
        )?;

        // Import persists provider facts before the core inventory. Complete an
        // interrupted write using those exact validated facts, not new input.
        if let Some(retained) = self
            .backend
            .state
            .environments
            .get(&resources.environment_id)
            .cloned()
        {
            let retained_realization = self
                .backend
                .state
                .realizations
                .get(&retained.realization_digest)
                .ok_or_else(HostControlError::provider_contract_mismatch)?
                .clone();
            if retained_realization.runtime_id != profile.runtime_id
                || retained_realization.project_id != profile.project_id
                || retained_realization.profile_id != profile.profile_id
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            let current = self.controller.profile(&profile.profile_id);
            if current
                .is_none_or(|current| current.realization_digest != retained.realization_digest)
            {
                let recovered = RegisteredEnvironmentProfile {
                    generation: retained_realization.profile_generation,
                    realization_digest: retained.realization_digest.clone(),
                    project_quota: current.map_or(project_quota, |current| current.project_quota),
                    ..profile.clone()
                };
                // These facts passed provider observation before the backend's
                // durable write. Finish that write, even if the process has
                // since changed; the new input is observed separately below.
                let environment = imported_environment_record(
                    &recovered,
                    retained.environment_generation,
                    &retained.readiness,
                    &retained.resources,
                );
                self.controller
                    .register_imported_environment(recovered, environment)?;
            }
        }
        if let Some(retained) = self
            .backend
            .state
            .environments
            .get(&resources.environment_id)
            && environment_generation < retained.environment_generation
            && require_exact_ownership(
                &retained.resources.container_ownership,
                &resources.container_ownership,
            )
            .is_ok()
        {
            environment_generation = retained.environment_generation;
        }
        if let Some(current) = self.controller.profile(&profile.profile_id) {
            realization.profile_generation = current.generation;
            profile.generation = current.generation;
            profile.contract_version = current.contract_version.clone();
            profile.realization_digest = realization.digest()?;
            let same_readiness = self
                .backend
                .state
                .environments
                .get(&resources.environment_id)
                .is_some_and(|retained| {
                    retained.environment_generation == environment_generation
                        && retained.readiness == readiness
                });
            if profile != *current || !same_readiness {
                profile.generation = current
                    .generation
                    .checked_add(1)
                    .ok_or_else(HostControlError::provider_contract_mismatch)?;
                realization.profile_generation = profile.generation;
                profile.realization_digest = realization.digest()?;
            }
        }
        self.prepare_environment_import(
            profile,
            realization,
            environment_generation,
            readiness,
            resources,
        )
    }

    pub fn import_environment(
        &mut self,
        profile: RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
        environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        resources: DockerResourceSet,
    ) -> Result<(), HostControlError> {
        let import = self.prepare_environment_import(
            profile,
            realization,
            environment_generation,
            readiness,
            resources,
        )?;
        let environment = self.backend.import_environment(
            &import.profile,
            import.realization.clone(),
            import.environment_generation,
            import.readiness.clone(),
            *import.resources.clone(),
        )?;
        self.finish_environment_import(import, environment)
    }

    pub fn prepare_environment_import(
        &self,
        mut profile: RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
        environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        resources: DockerResourceSet,
    ) -> Result<DockerFreshEnvironmentImport, HostControlError> {
        if self
            .controller
            .environment(&resources.environment_id)
            .is_none()
        {
            match self
                .backend
                .state
                .environments
                .get(&resources.environment_id)
            {
                Some(retained) if retained.realization_digest != profile.realization_digest => {
                    return Err(HostControlError::invalid(
                        "interrupted import must finish its retained revision",
                    ));
                }
                None if profile.generation <= self.controller.retired_profile_generation() => {
                    return Err(HostControlError::invalid(
                        "runtime import cannot reuse a retired revision",
                    ));
                }
                _ => {}
            }
        }
        if let Some(current) = self.controller.profile(&profile.profile_id)
            && current.generation == profile.generation
        {
            let mut comparable = profile.clone();
            comparable.contract_version = current.contract_version.clone();
            if comparable == *current {
                profile = comparable;
            }
        }
        let registration =
            imported_environment_record(&profile, environment_generation, &readiness, &resources);
        self.controller
            .validate_imported_environment_registration(&profile, &registration)?;
        self.backend.validate_import(
            &profile,
            &realization,
            environment_generation,
            &readiness,
            &resources,
        )?;
        if self.backend.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "Docker import cannot race pending mutation",
            ));
        }
        Ok(DockerFreshEnvironmentImport {
            profile,
            realization,
            environment_generation,
            readiness,
            resources: Box::new(resources),
        })
    }

    pub fn complete_environment_import(
        &mut self,
        import: DockerFreshEnvironmentImport,
        observed: DockerResourceSet,
    ) -> Result<(), HostControlError> {
        // Recheck owner metadata after the worker returns, before either write.
        let import = self.prepare_environment_import(
            import.profile,
            import.realization,
            import.environment_generation,
            import.readiness,
            *import.resources,
        )?;
        let environment = self.backend.commit_observed_environment(
            &import.profile,
            import.realization.clone(),
            import.environment_generation,
            import.readiness.clone(),
            observed,
        )?;
        self.finish_environment_import(import, environment)
    }

    fn finish_environment_import(
        &mut self,
        import: DockerFreshEnvironmentImport,
        environment: RuntimeEnvironmentRecord,
    ) -> Result<(), HostControlError> {
        let registration = imported_environment_record(
            &import.profile,
            import.environment_generation,
            &import.readiness,
            &import.resources,
        );
        if environment != registration {
            return Err(HostControlError::invalid(
                "Docker environment registration changed during import",
            ));
        }
        self.controller
            .register_imported_environment(import.profile, environment)
    }

    pub fn release_environment(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        environment_generation: u64,
        resources: &DockerResourceSet,
    ) -> Result<bool, HostControlError> {
        let Some(fences) = self.release_environment_fences(
            runtime_id,
            project_id,
            environment_id,
            environment_generation,
            resources,
        )?
        else {
            return Ok(false);
        };
        self.unregister_environment(runtime_id, project_id, environment_id, &fences)
    }

    fn release_environment_fences(
        &self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        environment_generation: u64,
        resources: &DockerResourceSet,
    ) -> Result<Option<DockerControllerUnregistrationFences>, HostControlError> {
        if environment_generation == 0
            || self.controller.capability_snapshot()?.runtime_id != *runtime_id
            || resources.owner_id != *project_id
            || resources.environment_id != *environment_id
            || resources.target_fingerprint != *self.backend.state.target.fingerprint()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let core = self.controller.environment(environment_id);
        let backend = self.backend.state.environments.get(environment_id);
        let resource_fingerprint =
            DockerRuntimeRealization::fingerprint_imported_resources(resources)?;
        if core.is_some_and(|environment| {
            environment.project_id != *project_id
                || !(environment.environment_generation == environment_generation
                    && require_exact_ownership(
                        &environment.ownership,
                        &resources.container_ownership,
                    )
                    .is_ok()
                    || environment.environment_generation.checked_add(1)
                        == Some(environment_generation)
                        && require_same_ownership_lineage(
                            &environment.ownership,
                            &resources.container_ownership,
                        )
                        .is_ok())
        }) || backend.is_some_and(|environment| {
            !(environment.environment_generation == environment_generation
                && DockerRuntimeRealization::fingerprint_imported_resources(&environment.resources)
                    .as_ref()
                    == Ok(&resource_fingerprint)
                || environment.environment_generation.checked_add(1)
                    == Some(environment_generation)
                    && retained_resource_lineage_matches(&environment.resources, resources))
        }) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let core_fence = core.map(|environment| DockerControllerEnvironmentFence {
            profile_id: environment.profile_id.clone(),
            profile_generation: environment.profile_generation,
            environment_generation: environment.environment_generation,
        });
        let backend_fence = self
            .backend
            .environment_unregistration_fence(environment_id)?;
        let Some(current) = backend_fence.or_else(|| core_fence.clone()) else {
            return Ok(None);
        };
        let previous = core_fence.filter(|fence| fence != &current);
        Ok(Some(DockerControllerUnregistrationFences {
            previous,
            current,
        }))
    }

    pub fn unregister_environment(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        fences: &DockerControllerUnregistrationFences,
    ) -> Result<bool, HostControlError> {
        match self.complete_native_absence_inline(
            DockerControllerAdminRequest::UnregisterEnvironment {
                runtime_id: runtime_id.clone(),
                project_id: project_id.clone(),
                environment_id: environment_id.clone(),
                fences: fences.clone(),
            },
        )? {
            DockerControllerAdminResponse::Unregistered { removed, .. } => Ok(removed),
            _ => Err(HostControlError::provider_contract_mismatch()),
        }
    }

    fn validated_unregistration_fences(
        &self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        fences: &DockerControllerUnregistrationFences,
    ) -> Result<
        (
            DockerControllerEnvironmentFence,
            DockerControllerEnvironmentFence,
        ),
        HostControlError,
    > {
        fences.validate()?;
        let controller_fence = self
            .controller
            .environment(environment_id)
            .map(|environment| {
                fences.select(
                    &environment.profile_id,
                    environment.profile_generation,
                    environment.environment_generation,
                )
            })
            .transpose()?
            .unwrap_or(&fences.current);
        let observed_backend_fence = self
            .backend
            .environment_unregistration_fence(environment_id)?;
        let backend_fence = observed_backend_fence
            .as_ref()
            .map(|observed| {
                fences.select(
                    &observed.profile_id,
                    observed.profile_generation,
                    observed.environment_generation,
                )
            })
            .transpose()?
            .cloned()
            .unwrap_or_else(|| fences.current.clone());
        self.controller
            .validate_imported_environment_unregistration(
                runtime_id,
                project_id,
                environment_id,
                &controller_fence.profile_id,
                controller_fence.profile_generation,
                controller_fence.environment_generation,
            )?;
        self.backend.validate_environment_unregistration(
            runtime_id,
            project_id,
            environment_id,
            &backend_fence.profile_id,
            backend_fence.profile_generation,
            backend_fence.environment_generation,
        )?;
        Ok((controller_fence.clone(), backend_fence))
    }

    fn commit_environment_unregistration(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        fences: &DockerControllerUnregistrationFences,
    ) -> Result<bool, HostControlError> {
        let (controller_fence, backend_fence) =
            self.validated_unregistration_fences(runtime_id, project_id, environment_id, fences)?;
        let backend_removed = self.backend.unregister_environment(
            runtime_id,
            project_id,
            environment_id,
            &backend_fence.profile_id,
            backend_fence.profile_generation,
            backend_fence.environment_generation,
        )?;
        let controller_removed = self.controller.unregister_imported_environment(
            runtime_id,
            project_id,
            environment_id,
            &controller_fence.profile_id,
            controller_fence.profile_generation,
            controller_fence.environment_generation,
        )?;
        Ok(backend_removed || controller_removed)
    }

    /// Validate a native completion using owner metadata before any engine I/O.
    /// None means the request can finish using metadata only (including replay).
    pub fn prepare_native_absence(
        &self,
        request: &DockerControllerAdminRequest,
    ) -> Result<Option<DockerAbsenceCheck>, HostControlError> {
        let scope = match request {
            DockerControllerAdminRequest::UnregisterEnvironment {
                runtime_id,
                project_id,
                environment_id,
                fences,
            } => {
                self.validated_unregistration_fences(
                    runtime_id,
                    project_id,
                    environment_id,
                    fences,
                )?;
                self.controller
                    .claimed_delete_for_environment(environment_id)
                    .map(|_| (project_id.clone(), environment_id.clone()))
            }
            DockerControllerAdminRequest::ReleaseEnvironment {
                runtime_id,
                project_id,
                environment_id,
                environment_generation,
                resources,
            } => {
                if let Some(fences) = self.release_environment_fences(
                    runtime_id,
                    project_id,
                    environment_id,
                    *environment_generation,
                    resources,
                )? {
                    self.validated_unregistration_fences(
                        runtime_id,
                        project_id,
                        environment_id,
                        &fences,
                    )?;
                    self.controller
                        .claimed_delete_for_environment(environment_id)
                        .map(|_| (project_id.clone(), environment_id.clone()))
                } else {
                    None
                }
            }
            DockerControllerAdminRequest::CompleteDeleteEnvironment { fence, result } => {
                if *result == DeleteHostResult::Deleted {
                    if let Some(claim) = self.controller.pending_delete_claim(fence) {
                        if self
                            .backend
                            .state
                            .environments
                            .contains_key(&claim.request.environment_id)
                            || self
                                .backend
                                .state
                                .realizations
                                .values()
                                .any(|realization| realization.profile_id == claim.profile_id)
                        {
                            return Err(HostControlError::invalid(
                                "Delete completion still has a Docker registration",
                            ));
                        }
                        Some((
                            claim
                                .request
                                .project_id
                                .clone()
                                .expect("validated Delete project"),
                            claim.request.environment_id.clone(),
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            DockerControllerAdminRequest::CompleteFreshLaunch {
                fence,
                result: DockerFreshHostResult::NoEffect { error_code },
            } => {
                if *error_code == RuntimeControllerErrorCode::Uncertain {
                    return Err(HostControlError::invalid(
                        "Fresh no-effect cannot assert uncertainty",
                    ));
                }
                let claim = self.controller.fresh_claim_for_completion(fence)?;
                if self.controller.prepare_fresh_completion(fence)?.is_some()
                    || self
                        .backend
                        .state
                        .environments
                        .contains_key(&claim.environment_id)
                {
                    None
                } else {
                    Some((claim.project_id, claim.environment_id))
                }
            }
            _ => {
                return Err(HostControlError::invalid(
                    "native completion does not require an absence check",
                ));
            }
        };
        scope
            .map(|(project_id, environment_id)| {
                Ok(DockerAbsenceCheck {
                    request_digest: Digest::of_json(&serde_json::json!(request))
                        .map_err(|_| HostControlError::provider_contract_mismatch())?,
                    target_fingerprint: self.backend.state.target.fingerprint().clone(),
                    project_id,
                    environment_id,
                })
            })
            .transpose()
    }

    pub fn complete_native_absence(
        &mut self,
        request: DockerControllerAdminRequest,
        observation: Option<(DockerAbsenceCheck, Result<bool, RuntimeBackendFailure>)>,
    ) -> Result<DockerControllerAdminResponse, HostControlError> {
        let observed = match (self.prepare_native_absence(&request)?, observation) {
            (None, None) => None,
            (Some(expected), Some((check, result))) if expected == check => Some(result),
            _ => return Err(HostControlError::provider_contract_mismatch()),
        };
        let require_absent = || match &observed {
            Some(Ok(false)) => Err(HostControlError::invalid(
                "owned Docker resources are not proven absent",
            )),
            Some(Err(failure)) => Err(HostControlError::backend_failure(failure.retryable)),
            Some(Ok(true)) | None => Ok(()),
        };
        match request {
            DockerControllerAdminRequest::UnregisterEnvironment {
                runtime_id,
                project_id,
                environment_id,
                fences,
            } => {
                require_absent()?;
                let removed = self.commit_environment_unregistration(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    &fences,
                )?;
                Ok(DockerControllerAdminResponse::Unregistered {
                    runtime_id,
                    project_id,
                    environment_id,
                    fences,
                    removed,
                })
            }
            DockerControllerAdminRequest::ReleaseEnvironment {
                runtime_id,
                project_id,
                environment_id,
                environment_generation,
                resources,
            } => {
                require_absent()?;
                if let Some(fences) = self.release_environment_fences(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    environment_generation,
                    &resources,
                )? {
                    self.commit_environment_unregistration(
                        &runtime_id,
                        &project_id,
                        &environment_id,
                        &fences,
                    )?;
                }
                Ok(DockerControllerAdminResponse::Released {
                    runtime_id,
                    project_id,
                    environment_id,
                    environment_generation,
                })
            }
            DockerControllerAdminRequest::CompleteDeleteEnvironment { fence, result } => {
                require_absent()?;
                self.controller
                    .complete_delete(&fence, result)
                    .map(|receipt| DockerControllerAdminResponse::DeleteCompleted { receipt })
            }
            DockerControllerAdminRequest::CompleteFreshLaunch {
                fence,
                result: DockerFreshHostResult::NoEffect { error_code },
            } => {
                let receipt =
                    if let Some(receipt) = self.controller.prepare_fresh_completion(&fence)? {
                        receipt
                    } else if observed.is_some_and(|result| result.unwrap_or(false)) {
                        self.controller.finish_fresh_no_effect(&fence, error_code)?
                    } else {
                        self.controller.finish_fresh_uncertain(&fence)?
                    };
                Ok(DockerControllerAdminResponse::FreshCompleted { receipt })
            }
            _ => Err(HostControlError::invalid(
                "native completion does not require an absence check",
            )),
        }
    }

    fn complete_native_absence_inline(
        &mut self,
        request: DockerControllerAdminRequest,
    ) -> Result<DockerControllerAdminResponse, HostControlError> {
        let observation = self.prepare_native_absence(&request)?.map(|check| {
            let result = check.inspect(self.backend.provider.as_mut());
            (check, result)
        });
        self.complete_native_absence(request, observation)
    }

    #[must_use]
    pub fn installation_quota(&self) -> RuntimeControllerQuota {
        self.controller.installation_quota()
    }

    pub fn capability_snapshot(
        &self,
    ) -> Result<RuntimeControllerCapabilitySnapshot, HostControlError> {
        self.controller.capability_snapshot()
    }

    pub fn runtime_owns_environment(&self, environment: &Id) -> bool {
        self.controller.runtime_owns_environment(environment)
    }

    pub fn project_definition_for_capability(
        &self,
        project: &spacesuit_core::runtime_control::ProjectCapability,
    ) -> Result<spacesuit_core::runtime_control::PreparedProjectDefinition, HostControlError> {
        if self
            .controller
            .published_project_revision(&project.project_id)
            != Some(project.definition_revision)
        {
            return Err(HostControlError::invalid(
                "project capability revision changed",
            ));
        }
        self.controller
            .load_published_project_definition(&project.runtime_id, &project.project_id)
    }

    pub fn handle(
        &mut self,
        request: RuntimeControllerRequest,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        reject_service_recovery_key(&request.idempotency_key)?;
        self.controller.handle(request, &mut self.backend)
    }

    pub fn handle_remote(
        &mut self,
        request: RuntimeControllerRemoteRequest,
        now_ms: u64,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        reject_service_recovery_key(request.idempotency_key())?;
        request.validate()?;
        use spacesuit_core::runtime_control::RuntimeOperationKind;
        let result = match request {
            RuntimeControllerRemoteRequest::CreateRuntime(request) => {
                self.admit_runtime_launch(request, now_ms)
            }
            RuntimeControllerRemoteRequest::RuntimeOperation(request) => match request.operation {
                RuntimeOperationKind::ObserveOperation => self.controller.runtime_launch_status(
                    &request.runtime_id,
                    &request.project_id,
                    &request.operation_id,
                    request.idempotency_key,
                ),
                RuntimeOperationKind::CancelRuntimeEnvironment => {
                    self.backend.store.ensure_writable()?;
                    self.controller.cancel_runtime_launch(
                        &request.runtime_id,
                        &request.project_id,
                        &request.operation_id,
                        request.idempotency_key,
                    )
                }
                RuntimeOperationKind::RetryRuntimeEnvironment => {
                    self.backend.store.ensure_writable()?;
                    self.controller.retry_runtime_launch(
                        &request.runtime_id,
                        &request.project_id,
                        &request.operation_id,
                        request.idempotency_key,
                        now_ms,
                    )
                }
            },
            request => return self.controller.handle_remote(request, &mut self.backend),
        };
        result
            .map(RuntimeControllerRemoteReceipt::Launch)
            .map_err(|reason| match reason {
                RuntimeLaunchReason::RuntimeUnavailable | RuntimeLaunchReason::Uncertain => {
                    HostControlError::backend_failure(true)
                }
                _ => HostControlError::invalid("runtime launch request rejected"),
            })
    }

    pub fn prepare_environment_observation(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<DockerRetainedExecution, RuntimeControllerError> {
        reject_service_recovery_key(&request.idempotency_key).map_err(|_| {
            RuntimeControllerError::new(RuntimeControllerErrorCode::Forbidden, false)
        })?;
        let core = self.controller.prepare_environment_observation(request)?;
        let environment = self
            .backend
            .state
            .environments
            .get(&request.environment_id)
            .cloned()
            .ok_or_else(|| {
                RuntimeControllerError::new(RuntimeControllerErrorCode::Registration, false)
            })?;
        let realization = self.backend.realization(&core.profile).map_err(|failure| {
            RuntimeControllerError::new(RuntimeControllerErrorCode::Runtime, failure.retryable)
        })?;
        Ok(DockerRetainedExecution {
            core,
            environment,
            realization,
            pending: None,
            completed: false,
        })
    }

    /// Persist the selected key before the existing lifecycle worker touches
    /// SSH. A failed attachment leaves its intent available for an exact retry.
    pub fn prepare_client_attachment(
        &mut self,
        request: &DockerRuntimeClientRequest,
    ) -> Result<DockerRetainedExecution, HostControlError> {
        self.backend.store.ensure_writable()?;
        if request.contract_version != "5.0.0"
            || normalize_ed25519_public_key(request.public_key.as_bytes()).as_ref()
                != Some(&request.public_key)
            || !self
                .controller
                .runtime_manages_environment(&request.environment_id)
        {
            return Err(HostControlError::invalid(
                "client attachment scope or key is invalid",
            ));
        }
        let environment = self
            .controller
            .environment(&request.environment_id)
            .ok_or_else(HostControlError::partial_state)?;
        let profile = self
            .controller
            .profile(&environment.profile_id)
            .ok_or_else(HostControlError::partial_state)?;
        if profile.runtime_id != request.runtime_id || profile.project_id != request.project_id {
            return Err(HostControlError::invalid(
                "client attachment scope does not match",
            ));
        }
        let observation = observation_request(profile, &request.environment_id)
            .map_err(|_| HostControlError::partial_state())?;
        let mut job = self
            .prepare_environment_observation(&observation)
            .map_err(|_| HostControlError::partial_state())?;
        self.commit_environment_inspection(&job, None)?;
        if !job.environment.resources.running
            || job.environment.resources.network_access == crate::DockerNetworkAccess::Isolated
            || Some(&request.public_key)
                == job
                    .environment
                    .readiness
                    .radio_authorized_public_key
                    .as_ref()
            || Some(&request.public_key) == job.environment.readiness.ssh_host_public_key.as_ref()
            || job
                .environment
                .pending_desktop_public_key
                .as_ref()
                .is_some_and(|key| key != &request.public_key)
        {
            return Err(HostControlError::invalid(
                "environment cannot accept this client key",
            ));
        }
        if job.environment.pending_desktop_public_key.as_ref() != Some(&request.public_key) {
            job.environment.pending_desktop_public_key = Some(request.public_key.clone());
            let mut next = self.backend.state.clone();
            next.environments
                .insert(request.environment_id.clone(), job.environment.clone());
            self.backend.store.save(&next)?;
            self.backend.state = next;
        }
        Ok(job)
    }

    pub fn complete_client_attachment(
        &mut self,
        job: &DockerRetainedExecution,
        connection: DockerRuntimeClientConnection,
    ) -> Result<DockerRuntimeClientConnection, HostControlError> {
        if connection.runtime_id != job.core.profile.runtime_id
            || connection.environment_generation != job.environment.environment_generation
            || connection.plan_fingerprint != job.realization.plan_fingerprint
            || Some(&connection.public_key) != job.environment.pending_desktop_public_key.as_ref()
            || !connection.resources.running
            || !connection.process.running
            || connection.process.primary_container_id
                != connection.resources.container_ownership.resource_id
            || connection.runtime.primary_container_id != connection.process.primary_container_id
            || connection.process.app_server_instance_id
                != job.environment.readiness.app_server_instance_id
            || job
                .environment
                .readiness
                .ssh_host_public_key
                .as_ref()
                .is_some_and(|key| key != &connection.ssh.host_public_key)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let mut environment = job.environment.clone();
        environment.readiness = DockerEnvironmentReadinessRegistration::for_clients(
            &connection.process,
            &connection.ssh,
            connection.public_key.as_bytes(),
            environment
                .readiness
                .radio_authorized_public_key
                .as_ref()
                .map(|key| key.as_bytes()),
        )?;
        environment.resources = connection.resources.clone();
        environment.pending_desktop_public_key = None;
        let receipt = self.complete_service_inspection(
            job,
            DockerServiceObservation {
                environment,
                needs_recovery: false,
            },
        )?;
        if receipt.is_some_and(|receipt| receipt.error_code.is_some()) {
            return Err(HostControlError::partial_state());
        }
        Ok(connection)
    }

    pub fn complete_environment_observation(
        &mut self,
        job: &DockerRetainedExecution,
        result: Result<Option<DockerServiceObservation>, RuntimeBackendFailure>,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        let observed = match result {
            Ok(observed) => observed,
            Err(failure) => {
                let receipt = RuntimeControllerReceipt::failed(
                    &job.core.request,
                    RuntimeControllerError::new(
                        if failure.may_have_mutated {
                            RuntimeControllerErrorCode::Uncertain
                        } else {
                            RuntimeControllerErrorCode::Runtime
                        },
                        failure.retryable,
                    ),
                );
                receipt.validate_for_request(&job.core.request)?;
                return Ok(receipt);
            }
        };
        self.commit_environment_inspection(job, observed.as_ref())?;
        let observation = observed.map_or(RuntimeEnvironmentObservation::Absent, |observed| {
            observation(
                &observed.environment,
                observed.environment.readiness.app_server_process_generation,
            )
        });
        self.controller.complete_environment_observation(
            &job.core.request,
            &job.core.environment,
            observation,
        )
    }

    /// Select one retained environment using metadata only. The returned job
    /// owns no store and its inspection cannot start or stop compute.
    pub fn next_service_inspection(
        &self,
        after: &mut Option<Id>,
    ) -> Result<Option<DockerRetainedExecution>, HostControlError> {
        self.backend.store.ensure_writable()?;
        if self.backend.state.pending.is_some()
            || self.controller.pending_retained_execution()?.is_some()
        {
            return Ok(None);
        }
        let snapshot = self.controller.capability_snapshot()?;
        let Some(capability) = snapshot
            .environments
            .iter()
            .find(|environment| {
                after
                    .as_ref()
                    .is_none_or(|after| environment.environment_id > *after)
            })
            .or_else(|| snapshot.environments.first())
        else {
            *after = None;
            return Ok(None);
        };
        *after = Some(capability.environment_id.clone());
        if !capability.restart_supported
            || self
                .controller
                .runtime_deletion_pending(&capability.environment_id)
        {
            return Ok(None);
        }
        let recorded = self
            .controller
            .environment(&capability.environment_id)
            .cloned()
            .ok_or_else(HostControlError::partial_state)?;
        let profile = self
            .controller
            .profile(&recorded.profile_id)
            .cloned()
            .ok_or_else(HostControlError::partial_state)?;
        let environment = self
            .backend
            .state
            .environments
            .get(&recorded.environment_id)
            .cloned()
            .ok_or_else(HostControlError::partial_state)?;
        let realization = self
            .backend
            .realization(&profile)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        let request = observation_request(&profile, &recorded.environment_id)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        Ok(Some(DockerRetainedExecution {
            core: RuntimeRetainedExecution {
                request,
                profile,
                environment: recorded,
            },
            environment,
            realization,
            pending: None,
            completed: false,
        }))
    }

    /// Publish inspected facts and, only when services are absent on running
    /// compute, admit repair. All provider work runs on the lifecycle worker.
    pub fn complete_service_inspection(
        &mut self,
        job: &DockerRetainedExecution,
        observed: DockerServiceObservation,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        self.commit_environment_inspection(job, Some(&observed))?;
        let current = imported_environment_record(
            &job.core.profile,
            observed.environment.environment_generation,
            &observed.environment.readiness,
            &observed.environment.resources,
        );
        let receipt = if current != job.core.environment {
            Some(self.controller.complete_environment_observation(
                &job.core.request,
                &job.core.environment,
                observation(
                    &observed.environment,
                    observed.environment.readiness.app_server_process_generation,
                ),
            )?)
        } else {
            None
        };
        if receipt
            .as_ref()
            .is_some_and(|receipt| receipt.error_code.is_some())
        {
            return Ok(receipt);
        }
        if !observed.needs_recovery {
            // An intentional stop is an observation, not a service repair.
            return Ok(if observed.environment.resources.running {
                receipt
            } else {
                None
            });
        }
        let digest = Digest::of_json(&serde_json::json!({
            "profile": job.core.profile.realization_digest,
            "environmentId": current.environment_id,
            "environmentGeneration": current.environment_generation,
            "processGeneration": current.app_server_process_generation,
            "computeInstanceId": observed.environment.resources.compute_instance_id,
        }))
        .map_err(|_| HostControlError::invalid("service recovery identity is invalid"))?;
        let request = RuntimeControllerRequest {
            operation: RuntimeControllerOperation::RestartEnvironment,
            project_id: Some(job.core.profile.project_id.clone()),
            profile_generation: Some(job.core.profile.generation),
            expected_environment_generation: Some(current.environment_generation),
            idempotency_key: Id::new(format!(
                "{SERVICE_RECOVERY_PREFIX}{}",
                &digest.as_str()[7..39]
            ))?,
            ..job.core.request.clone()
        };
        self.controller
            .admit_retained_execution(request, &mut self.backend)
    }

    fn commit_environment_inspection(
        &mut self,
        job: &DockerRetainedExecution,
        observed: Option<&DockerServiceObservation>,
    ) -> Result<(), HostControlError> {
        self.backend.store.ensure_writable()?;
        if self.backend.state.pending.is_some()
            || self.controller.pending_retained_execution()?.is_some()
            || self
                .controller
                .runtime_deletion_pending(&job.core.environment.environment_id)
        {
            return Err(HostControlError::partial_state());
        }
        if self
            .controller
            .environment(&job.core.environment.environment_id)
            != Some(&job.core.environment)
            || self.controller.profile(&job.core.profile.profile_id) != Some(&job.core.profile)
            || self
                .backend
                .state
                .environments
                .get(&job.core.environment.environment_id)
                != Some(&job.environment)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let Some(observed) = observed else {
            return Ok(());
        };
        if observed.environment.realization_digest != job.environment.realization_digest
            || observed.environment.environment_generation != job.environment.environment_generation
            || observed.environment.resources.container_ownership
                != job.environment.resources.container_ownership
            || !job
                .realization
                .accepts_resources(&observed.environment.resources)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        observed
            .environment
            .readiness
            .validate_for_resources(&observed.environment.resources)?;
        if observed.environment != job.environment {
            let mut next = self.backend.state.clone();
            next.environments.insert(
                job.core.environment.environment_id.clone(),
                observed.environment.clone(),
            );
            self.backend.store.save(&next)?;
            self.backend.state = next;
        }
        Ok(())
    }

    /// Synchronous caller of the same inspection/admission/repair sequence.
    /// The server uses its three separate phases on the existing worker.
    pub fn recover_next_environment(
        &mut self,
        after: &mut Option<Id>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if let Some(pending) = &self.backend.state.pending {
            return if pending.recovery_only {
                self.controller
                    .execute_pending_retained(&mut self.backend)
                    .map(Some)
            } else {
                Ok(None)
            };
        }
        let Some(job) = self.next_service_inspection(after)? else {
            return Ok(None);
        };
        let observed = self
            .backend
            .effects()
            .inspect_services(&job)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        let result = self.complete_service_inspection(&job, observed)?;
        if self.controller.pending_retained_execution()?.is_some() {
            return self
                .controller
                .execute_pending_retained(&mut self.backend)
                .map(Some);
        }
        Ok(result)
    }

    pub fn register_fresh_host(
        &mut self,
        registration: FreshHostRegistration,
    ) -> Result<(), HostControlError> {
        if registration.target_fingerprint != *self.backend.state.target.fingerprint() {
            return Err(HostControlError::invalid(
                "Fresh host target differs from the controller target",
            ));
        }
        self.controller.register_fresh_host(registration)
    }

    pub fn revoke_fresh_host(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<(), HostControlError> {
        self.controller.revoke_fresh_host(runtime, host, generation)
    }

    pub fn begin_fresh_wait(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<spacesuit_core::runtime_control::FreshWaitLease, HostControlError> {
        self.controller.begin_fresh_wait(runtime, host, generation)
    }

    pub fn begin_host_wait(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<spacesuit_core::runtime_control::FreshWaitLease, HostControlError> {
        self.controller.begin_host_wait(runtime, host, generation)
    }

    pub fn claim_delete(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<Option<DeleteClaim>, HostControlError> {
        self.controller.claim_delete(runtime, host, generation)
    }

    pub fn complete_delete(
        &mut self,
        fence: &DeleteClaimFence,
        result: DeleteHostResult,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        match self.complete_native_absence_inline(
            DockerControllerAdminRequest::CompleteDeleteEnvironment {
                fence: fence.clone(),
                result,
            },
        )? {
            DockerControllerAdminResponse::DeleteCompleted { receipt } => Ok(receipt),
            _ => Err(HostControlError::provider_contract_mismatch()),
        }
    }

    pub fn end_fresh_wait(&mut self) {
        self.controller.end_fresh_wait();
    }

    pub fn claim_fresh_launch(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<Option<FreshClaim>, HostControlError> {
        self.controller
            .claim_fresh_launch(runtime, host, generation)
    }

    pub fn complete_fresh_launch(
        &mut self,
        fence: FreshClaimFence,
        result: DockerFreshHostResult,
    ) -> Result<FreshReceipt, HostControlError> {
        self.controller.fresh_claim_for_completion(&fence)?;
        match result {
            DockerFreshHostResult::Created { import } => {
                if let Some(receipt) = self.prepare_fresh_environment_import(&fence, &import)? {
                    return Ok(receipt);
                }
                let environment = self.backend.import_environment(
                    &import.profile,
                    import.realization.clone(),
                    import.environment_generation,
                    import.readiness.clone(),
                    *import.resources.clone(),
                )?;
                self.finish_fresh_environment_import(&fence, *import, environment)
            }
            DockerFreshHostResult::NoEffect { error_code } => {
                match self.complete_native_absence_inline(
                    DockerControllerAdminRequest::CompleteFreshLaunch {
                        fence,
                        result: DockerFreshHostResult::NoEffect { error_code },
                    },
                )? {
                    DockerControllerAdminResponse::FreshCompleted { receipt } => Ok(receipt),
                    _ => Err(HostControlError::provider_contract_mismatch()),
                }
            }
            DockerFreshHostResult::Uncertain => self.controller.finish_fresh_uncertain(&fence),
        }
    }

    pub fn prepare_fresh_environment_import(
        &self,
        fence: &FreshClaimFence,
        import: &DockerFreshEnvironmentImport,
    ) -> Result<Option<FreshReceipt>, HostControlError> {
        let claim = self.controller.fresh_claim_for_completion(fence)?;
        if import.resources.environment_instance_id != claim.environment_instance_id {
            return Err(HostControlError::invalid(
                "Fresh import instance differs from its claim",
            ));
        }
        self.backend.validate_import(
            &import.profile,
            &import.realization,
            import.environment_generation,
            &import.readiness,
            &import.resources,
        )?;
        let registration = imported_environment_record(
            &import.profile,
            import.environment_generation,
            &import.readiness,
            &import.resources,
        );
        let receipt =
            self.controller
                .validate_fresh_import(fence, &import.profile, &registration)?;
        if receipt.is_none() && self.backend.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "Docker import cannot race pending mutation",
            ));
        }
        Ok(receipt)
    }

    pub fn complete_fresh_environment_import(
        &mut self,
        fence: &FreshClaimFence,
        import: DockerFreshEnvironmentImport,
        observed: DockerResourceSet,
    ) -> Result<FreshReceipt, HostControlError> {
        if let Some(receipt) = self.prepare_fresh_environment_import(fence, &import)? {
            return Ok(receipt);
        }
        let environment = self.backend.commit_observed_environment(
            &import.profile,
            import.realization.clone(),
            import.environment_generation,
            import.readiness.clone(),
            observed,
        )?;
        self.finish_fresh_environment_import(fence, import, environment)
    }

    fn finish_fresh_environment_import(
        &mut self,
        fence: &FreshClaimFence,
        import: DockerFreshEnvironmentImport,
        environment: RuntimeEnvironmentRecord,
    ) -> Result<FreshReceipt, HostControlError> {
        let registration = imported_environment_record(
            &import.profile,
            import.environment_generation,
            &import.readiness,
            &import.resources,
        );
        if environment != registration {
            return Err(HostControlError::invalid(
                "Fresh Docker registration changed during import",
            ));
        }
        self.controller
            .finish_fresh_created(fence, import.profile, environment)
    }
}

fn imported_environment_record(
    profile: &RegisteredEnvironmentProfile,
    environment_generation: u64,
    readiness: &DockerEnvironmentReadinessRegistration,
    resources: &DockerResourceSet,
) -> RuntimeEnvironmentRecord {
    RuntimeEnvironmentRecord {
        runtime_id: profile.runtime_id.clone(),
        project_id: profile.project_id.clone(),
        environment_id: resources.environment_id.clone(),
        profile_id: profile.profile_id.clone(),
        profile_generation: profile.generation,
        environment_generation,
        app_server_process_generation: readiness.app_server_process_generation,
        running: resources.running,
        restart_supported: resources.network_access != crate::DockerNetworkAccess::Isolated,
        retained_workspace: true,
        retained_codex_home: true,
        ownership: resources.container_ownership.clone(),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerFreshEnvironmentImport {
    pub profile: RegisteredEnvironmentProfile,
    pub realization: DockerRuntimeRealization,
    pub environment_generation: u64,
    pub readiness: DockerEnvironmentReadinessRegistration,
    pub resources: Box<DockerResourceSet>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DockerFreshHostResult {
    Created {
        import: Box<DockerFreshEnvironmentImport>,
    },
    NoEffect {
        #[serde(
            rename = "errorCode",
            deserialize_with = "deserialize_fresh_no_effect_code"
        )]
        error_code: RuntimeControllerErrorCode,
    },
    Uncertain,
}

fn deserialize_fresh_no_effect_code<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<RuntimeControllerErrorCode, D::Error> {
    let code = RuntimeControllerErrorCode::deserialize(deserializer)?;
    if code == RuntimeControllerErrorCode::Uncertain {
        return Err(serde::de::Error::custom("no-effect excludes uncertainty"));
    }
    Ok(code)
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[allow(clippy::large_enum_variant)] // One bounded admin frame; preserve the existing import API.
pub enum DockerControllerAdminRequest {
    #[serde(rename_all = "camelCase")]
    DescribeRuntimeEnvironment {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
    },
    RemoveRuntimeComponents {
        request: RuntimeControllerRequest,
        preview: Box<spacesuit_core::operations::DestructivePreview>,
    },
    #[serde(rename_all = "camelCase")]
    PreviewRuntimeRemoval {
        operation: spacesuit_core::operations::DestructiveOperation,
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        scopes: Vec<spacesuit_core::operations::DurabilityScope>,
    },
    AttachRuntimeClient {
        request: DockerRuntimeClientRequest,
    },
    LaunchRuntime {
        request: RuntimeLaunchRequest,
    },
    RuntimeLaunchStatus {
        request: RuntimeOperationRequest,
    },
    RuntimeMaintenanceResult {
        request: RuntimeOperationRequest,
    },
    PrepareRuntimeMaintenance {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        idempotency_key: Id,
        maintenance: RuntimeMaintenance,
    },
    CancelRuntimeLaunch {
        request: RuntimeOperationRequest,
    },
    RemoveRuntimeLaunch {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "projectId")]
        project_id: Id,
        #[serde(rename = "operationId")]
        operation_id: Id,
        #[serde(rename = "idempotencyKey")]
        idempotency_key: Id,
    },
    RetryRuntimeLaunch {
        request: RuntimeLaunchRetryRequest,
    },
    RegisterFreshHost {
        registration: FreshHostRegistration,
    },
    RevokeFreshHost {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    WaitAndClaimFreshLaunch {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    WaitAndClaimHostOperation {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    CompleteDeleteEnvironment {
        fence: DeleteClaimFence,
        result: DeleteHostResult,
    },
    CompleteFreshLaunch {
        fence: FreshClaimFence,
        result: DockerFreshHostResult,
    },
    QueryInstallationQuota {},
    ReconcileEnvironment {
        plan_fingerprint: Digest,
        project_quota: RuntimeControllerQuota,
        environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        resources: Box<DockerResourceSet>,
    },
    ReleaseEnvironment {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        environment_generation: u64,
        resources: Box<DockerResourceSet>,
    },
    ImportEnvironment {
        profile: RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
        environment_generation: u64,
        readiness: DockerEnvironmentReadinessRegistration,
        resources: Box<DockerResourceSet>,
    },
    UnregisterEnvironment {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        fences: DockerControllerUnregistrationFences,
    },
    // These private v5 requests retain their canonical flat operation shape.
    // They are not alternatives in either public control request union.
    #[serde(untagged)]
    BeginProjectPublication(BeginPublicationRequest),
    #[serde(untagged)]
    WriteProjectPublication(PublicationChunk),
    #[serde(untagged)]
    CommitProjectPublication(CommitPublicationRequest),
    #[serde(untagged)]
    AbortProjectPublication(AbortPublicationRequest),
    #[serde(untagged)]
    UnregisterProject(UnregisterProjectRequest),
    #[serde(untagged)]
    ProjectStatus(ProjectStatusRequest),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerControllerEnvironmentFence {
    pub profile_id: Id,
    pub profile_generation: u64,
    pub environment_generation: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerControllerUnregistrationFences {
    pub previous: Option<DockerControllerEnvironmentFence>,
    pub current: DockerControllerEnvironmentFence,
}

impl DockerControllerUnregistrationFences {
    fn validate(&self) -> Result<(), HostControlError> {
        if self.current.profile_generation == 0 || self.current.environment_generation == 0 {
            return Err(HostControlError::invalid(
                "Docker Controller unregistration fence is invalid",
            ));
        }
        if let Some(previous) = &self.previous
            && (previous.profile_generation == 0
                || previous.environment_generation == 0
                || previous.profile_id != self.current.profile_id
                || previous.profile_generation > self.current.profile_generation
                || previous.environment_generation > self.current.environment_generation)
        {
            return Err(HostControlError::invalid(
                "Docker Controller unregistration fences are crossed",
            ));
        }
        Ok(())
    }

    fn select(
        &self,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<&DockerControllerEnvironmentFence, HostControlError> {
        self.validate()?;
        let matches = |fence: &DockerControllerEnvironmentFence| {
            fence.profile_id == *profile_id
                && fence.profile_generation == profile_generation
                && fence.environment_generation == environment_generation
        };
        if matches(&self.current) {
            Ok(&self.current)
        } else if let Some(previous) = &self.previous
            && matches(previous)
        {
            Ok(previous)
        } else {
            Err(HostControlError::invalid(
                "Docker Controller unregistration does not match its recorded fences",
            ))
        }
    }
}

/// Applied Controller facts for read-only export and recreate preparation.
/// The native client must not persist this as its own lifecycle authority.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeEnvironmentDescription {
    pub runtime_id: Id,
    pub configuration_digest: Digest,
    pub plan_fingerprint: Digest,
    pub resources: DockerResourceSet,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DockerControllerAdminResponse {
    RuntimeEnvironment {
        description: Box<DockerRuntimeEnvironmentDescription>,
    },
    RuntimeMaintenancePrepared {
        request: RuntimeLaunchRequest,
        definition: Box<spacesuit_core::runtime_control::PreparedProjectDefinition>,
        plan_fingerprint: Digest,
    },
    RuntimeMaintenance {
        result: DockerRuntimeMaintenanceResult,
    },
    /// Private component completion reports retained state. It is never a
    /// whole-environment Deleted receipt and never triggers Hub unregistration.
    RuntimeComponentsRemoved {
        receipt: RuntimeControllerReceipt,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<spacesuit_core::operations::DestructiveResult>,
    },
    #[serde(rename_all = "camelCase")]
    RuntimeRemovalPreview {
        #[serde(
            rename = "launchOperation",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        launch_operation: Option<Id>,
        runtime_id: Id,
        fence: Option<DockerControllerEnvironmentFence>,
        preview: Box<spacesuit_core::operations::DestructivePreview>,
    },
    RuntimeClient {
        connection: Box<DockerRuntimeClientConnection>,
    },
    RuntimeLaunch {
        receipt: RuntimeLaunchReceipt,
    },
    RuntimeLaunchFailed {
        reason: RuntimeLaunchReason,
    },
    Released {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        environment_generation: u64,
    },
    FreshHostRegistered {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    FreshHostRevoked {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    FreshClaim {
        claim: Box<FreshClaim>,
    },
    DeleteClaim {
        claim: Box<DeleteClaim>,
    },
    DeleteCompleted {
        receipt: RuntimeControllerReceipt,
    },
    FreshEmpty,
    FreshCompleted {
        receipt: FreshReceipt,
    },
    InstallationQuota {
        quota: RuntimeControllerQuota,
    },
    Registered {
        profile_id: Id,
        profile_generation: u64,
        app_server_process_generation: u64,
    },
    Unregistered {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        fences: DockerControllerUnregistrationFences,
        removed: bool,
    },
    Failed {
        failure: RuntimeControllerControlFailure,
    },
    #[serde(untagged)]
    ProjectPublication(PublicationReceipt),
    #[serde(untagged)]
    ProjectUnregistered(ProjectUnregistrationReceipt),
    #[serde(untagged)]
    ProjectStatus(ProjectStatus),
}

fn observation(
    environment: &DockerEnvironmentState,
    app_server_process_generation: u64,
) -> RuntimeEnvironmentObservation {
    RuntimeEnvironmentObservation::Present {
        environment_generation: environment.environment_generation,
        app_server_process_generation,
        running: environment.resources.running,
        retained_workspace: !environment
            .removed_resource_ids
            .contains(&environment.resources.workspace_ownership().resource_id),
        retained_codex_home: !environment
            .removed_resource_ids
            .contains(&environment.resources.codex_home_ownership().resource_id),
        ownership: Box::new(environment.resources.container_ownership.clone()),
    }
}

fn is_service_recovery(request: &RuntimeControllerRequest) -> bool {
    request
        .idempotency_key
        .as_str()
        .starts_with(SERVICE_RECOVERY_PREFIX)
}

fn reject_service_recovery_key(key: &Id) -> Result<(), HostControlError> {
    if key.as_str().starts_with(SERVICE_RECOVERY_PREFIX) {
        return Err(HostControlError::invalid(
            "service recovery identity is reserved for local reconciliation",
        ));
    }
    Ok(())
}

fn observation_request(
    profile: &RegisteredEnvironmentProfile,
    environment_id: &Id,
) -> Result<RuntimeControllerRequest, RuntimeBackendFailure> {
    let digest = Digest::of_json(&serde_json::json!({
        "runtimeId": profile.runtime_id,
        "environmentId": environment_id,
        "operation": "observe"
    }))
    .map_err(|_| definitive_failure())?;
    Ok(RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        operation: RuntimeControllerOperation::ObserveEnvironment,
        runtime_id: profile.runtime_id.clone(),
        project_id: None,
        environment_id: environment_id.clone(),
        profile_generation: None,
        expected_environment_generation: None,
        idempotency_key: Id::new(format!(
            "observe-{}",
            &digest.as_str().trim_start_matches("sha256:")[..24]
        ))
        .map_err(|_| definitive_failure())?,
        retain_state: None,
    })
}

const fn definitive_failure() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: false,
        may_have_mutated: false,
    }
}

const fn unavailable_failure() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: true,
        may_have_mutated: false,
    }
}

const fn uncertain_failure() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: true,
        may_have_mutated: true,
    }
}

fn ensure_private_directory(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            HostControlError::invalid("runtime controller path is not a regular directory"),
        ),
        Ok(_) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))
                    .map_err(|error| storage_failure(&error))?;
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path).map_err(|error| storage_failure(&error))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))
                    .map_err(|error| storage_failure(&error))?;
            }
            Ok(())
        }
        Err(error) => Err(storage_failure(&error)),
    }
}

fn reject_irregular_file(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if metadata.file_type().is_symlink()
                || !metadata.is_file()
                || metadata.len() > MAX_BACKEND_STATE_BYTES =>
        {
            Err(HostControlError::invalid(
                "Docker runtime state is not a bounded regular file",
            ))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(storage_failure(&error)),
    }
}

fn read_backend_state(path: &Path) -> Result<DockerRuntimeBackendState, HostControlError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| storage_failure(&error))?;
    let mut file = File::open(path).map_err(|error| storage_failure(&error))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.read_to_end(&mut bytes)
        .map_err(|error| storage_failure(&error))?;
    if bytes.len() as u64 != metadata.len() {
        return Err(HostControlError::invalid(
            "Docker runtime state changed while being read",
        ));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::invalid("Docker runtime state is corrupt"))
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), HostControlError> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|error| storage_failure(&error))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| storage_failure(&error))
}

fn recover_state_replace(path: &Path) -> Result<(), HostControlError> {
    let stage = path.with_extension("json.new");
    let backup = path.with_extension("json.previous");
    reject_irregular_file(path)?;
    reject_irregular_file(&stage)?;
    reject_irregular_file(&backup)?;
    if path.exists() {
        if stage.exists() {
            fs::remove_file(&stage).map_err(|error| storage_failure(&error))?;
        }
        if backup.exists() {
            sync_directory(
                path.parent().ok_or_else(|| {
                    HostControlError::invalid("Docker runtime state has no parent")
                })?,
            )?;
            fs::remove_file(&backup).map_err(|error| storage_failure(&error))?;
        }
    } else if backup.exists() {
        fs::rename(&backup, path).map_err(|error| storage_failure(&error))?;
        sync_directory(
            path.parent()
                .ok_or_else(|| HostControlError::invalid("Docker runtime state has no parent"))?,
        )?;
        if stage.exists() {
            fs::remove_file(&stage).map_err(|error| storage_failure(&error))?;
        }
    } else if stage.exists() {
        fs::remove_file(&stage).map_err(|error| storage_failure(&error))?;
    }
    Ok(())
}

fn storage_failure(error: &std::io::Error) -> HostControlError {
    HostControlError::backend_failure(matches!(
        error.kind(),
        std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock
    ))
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> Result<(), HostControlError> {
    File::open(path)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| storage_failure(&error))
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> Result<(), HostControlError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::{Arc, Mutex},
    };

    use base64::{Engine as _, engine::general_purpose};
    use spacesuit_core::{
        environment::ResourceLimits,
        host_control::OwnershipProof,
        runtime_control::{RuntimeControllerOutcome, RuntimeControllerQuota},
    };

    use super::*;
    use crate::{
        ContainerImage, DockerEngineAuthorityRequest, DockerEngineDurability, DockerGpuFunction,
        DockerGpuIntent, DockerGpuSelection, DockerGpuVendor, DockerNetworkAccess,
        DockerPrivateEnginePlan, DockerPrivateEngineResources, DockerProduct,
        DockerProjectionMountRecord, DockerRuntimeSecurityIntent,
    };

    fn target() -> DockerTarget {
        DockerTarget::new(DockerProduct::DockerDesktop, "default").unwrap()
    }

    struct LaunchCheckpointFixture {
        root: PathBuf,
        fake: Arc<Mutex<FakeDockerState>>,
    }

    impl LaunchCheckpointFixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "spacesuit-wp024-backend-{}-{}",
                std::process::id(),
                jiff::Timestamp::now().as_nanosecond()
            ));
            fs::create_dir(&root).unwrap();
            Self {
                root,
                fake: Arc::new(Mutex::new(FakeDockerState::default())),
            }
        }

        fn open(&self) -> DockerRuntimeControllerService {
            open_recovery_service(&self.root, &self.fake)
        }

        fn admit(&self, service: &mut DockerRuntimeControllerService) -> RuntimeLaunchExecution {
            self.admit_with_session(service, true)
        }

        fn admit_with_session(
            &self,
            service: &mut DockerRuntimeControllerService,
            has_session: bool,
        ) -> RuntimeLaunchExecution {
            use spacesuit_core::{
                configuration::ConfigurationDocument, projections::SecretBytes, runtime_control::*,
            };
            let configuration = ConfigurationDocument::from_yaml_bytes(br#"{"schema_version":"1","project":{"name":"project-1"},"workspace":{"mode":"local-only"}}"#).unwrap();
            let claim = spacesuit_core::projections::projection_target_claims(&configuration)
                .unwrap()
                .remove(0);
            let input = b"model = \"synthetic-canary\"\n";
            let definition: PreparedProjectDefinition = serde_json::from_value(serde_json::json!({
                "runtimeId":"runtime-1", "projectId":"project-1", "configuration":configuration.runtime_configuration().unwrap(),
                "imageIdentity":format!("sha256:{}", "a".repeat(64)), "platform":"linux/amd64",
                "projectQuota":{"maxEnvironments":2,"maxRunningEnvironments":2}, "liveBindings":[],
                "projections":[{"projectionId":"codex-configuration", "mechanism":"context", "outputs":[{
                    "delivery":"file", "target":claim.normalized_target, "permissions":384,
                    "sourceVersion":"auth-source-00000000000000000000000000000000",
                    "reference":{"runtimeId":"runtime-1", "projectId":"project-1", "objectId":"input", "consumer":"workspace",
                        "targetClaimId":claim.claim_id, "kind":"copied"}
                }]}]
            })).unwrap();
            let bytes = serde_json::to_vec(&definition).unwrap();
            let begin = service.begin_project_publication(serde_json::from_value(serde_json::json!({
                "contractVersion":"5.0.0", "operation":"begin-project-publication", "runtimeId":"runtime-1", "projectId":"project-1",
                "idempotencyKey":"begin-runtime-inputs", "expectedRevision":null, "declaredBytes":bytes.len()+input.len(),
                "objects":[{"objectId":"definition", "kind":"definition", "byteLength":bytes.len(), "digest":Digest::of_bytes(&bytes), "consumer":"controller"},
                    {"objectId":"input", "kind":"input", "byteLength":input.len(), "digest":Digest::of_bytes(input), "consumer":"workspace"}]
            })).unwrap()).unwrap();
            service
                .write_project_publication(&PublicationChunk {
                    contract_version: "5.0.0".into(),
                    operation: WritePublicationOperation::Write,
                    runtime_id: begin.runtime_id.clone(),
                    project_id: begin.project_id.clone(),
                    publication_id: begin.publication_id.clone(),
                    object_id: Id::new("definition").unwrap(),
                    offset: 0,
                    bytes: SecretBytes::new(bytes).unwrap(),
                })
                .unwrap();
            service
                .write_project_publication(&PublicationChunk {
                    contract_version: "5.0.0".into(),
                    operation: WritePublicationOperation::Write,
                    runtime_id: begin.runtime_id.clone(),
                    project_id: begin.project_id.clone(),
                    publication_id: begin.publication_id.clone(),
                    object_id: Id::new("input").unwrap(),
                    offset: 0,
                    bytes: SecretBytes::new(input.to_vec()).unwrap(),
                })
                .unwrap();
            service
                .commit_project_publication(&CommitPublicationRequest {
                    contract_version: "5.0.0".into(),
                    operation: CommitPublicationOperation::Commit,
                    runtime_id: begin.runtime_id.clone(),
                    project_id: begin.project_id.clone(),
                    publication_id: begin.publication_id,
                    idempotency_key: Id::new("commit-runtime-inputs").unwrap(),
                    expected_revision: None,
                    mode: PublicationMode::PublishLatest,
                    definition_object_id: Id::new("definition").unwrap(),
                })
                .unwrap();
            let receipt = service
                .admit_native_runtime_launch(
                    RuntimeLaunchRequest {
                        contract_version: "5.0.0".into(),
                        operation: CreateRuntimeOperation::Create,
                        runtime_id: begin.runtime_id,
                        project_id: begin.project_id,
                        definition_revision: 1,
                        idempotency_key: Id::new("runtime-create").unwrap(),
                        source_ref: None,
                        session_public_key: has_session.then(|| public_key(23)),
                        publication_id: None,
                        reconfigure: None,
                    },
                    100,
                )
                .unwrap();
            service
                .runtime_launch_execution(&receipt.operation_id, 101)
                .unwrap()
                .0
        }

        fn inputs(&self, execution: &RuntimeLaunchExecution) -> DockerRuntimeLaunchCheckpoint {
            let workspace = serde_json::from_value(serde_json::json!({
                "workspaceId":"runtime-workspace", "runtimePath":"/workspace",
                "creation":{"mode":"local-only", "initialBranch":"main"},
                "durability":"durable", "pushPolicy":"disabled-until-user-configures"
            }))
            .unwrap();
            DockerRuntimeLaunchCheckpoint::inputs(
                execution,
                Digest::of_text("runtime-plan"),
                ContainerImage::new(format!("sha256:{}", "a".repeat(64)))
                    .unwrap()
                    .digest(),
                workspace,
            )
        }

        fn resources(&self, checkpoint: &DockerRuntimeLaunchCheckpoint) -> DockerResourceSet {
            let mut resources = fake_resources_for(
                &target(),
                checkpoint.environment_id.as_str(),
                checkpoint.operation_id.as_str(),
                true,
            );
            resources.environment_instance_id = checkpoint.environment_instance_id.clone();
            resources.workspace_id = Id::new(checkpoint.workspace.workspace_id()).unwrap();
            resources
        }

        fn services_with_session(
            &self,
            service: &mut DockerRuntimeControllerService,
            has_session: bool,
        ) -> RuntimeLaunchExecution {
            let job = self.admit_with_session(service, has_session);
            let input = self.inputs(&job);
            service
                .commit_runtime_launch_checkpoint(input.clone(), 102)
                .unwrap();
            let effect = job.effect_id("ensure-workspace").unwrap();
            for event in [
                JournalEvent::Intent {
                    operation_id: effect.clone(),
                    idempotency_key: job.effect_id("ensure-workspace-key").unwrap(),
                    intent_digest: Digest::of_text("ensure"),
                },
                JournalEvent::Terminal {
                    operation_id: effect,
                    disposition: spacesuit_core::host_control::TerminalDisposition::Succeeded,
                },
            ] {
                service
                    .controller
                    .append_runtime_launch_event(&job.receipt.operation_id, 1, event, 103)
                    .unwrap();
            }
            let mut resources = self.resources(&input);
            if !has_session {
                resources.private_control_ingress = None;
            }
            let mut readiness = readiness(&resources, 1);
            readiness.desktop_authorized_public_key = None;
            readiness.radio_authorized_public_key = job.request.session_public_key.clone();
            if !has_session {
                readiness.ssh_endpoint = None;
                readiness.ssh_host_public_key = None;
            }
            let runtime = CodexRuntimeIdentity {
                primary_container_id: resources.container_ownership.resource_id.clone(),
                installed_path: "/usr/local/bin/codex".into(),
                release: "0.116.0".into(),
                architecture: crate::DockerHostArchitecture::Amd64,
                runtime_digest: readiness.app_server_runtime_digest.clone(),
            };
            let resources = input.with_resources(resources);
            service
                .commit_runtime_launch_checkpoint(resources.clone(), 104)
                .unwrap();
            service
                .commit_runtime_launch_checkpoint(resources.with_services(readiness, runtime), 105)
                .unwrap();
            job
        }
    }

    impl Drop for LaunchCheckpointFixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    // C11/I03/S09: attachment persists authority before effects, survives
    // reopening, and cannot cross the selected environment or client identity.
    #[test]
    fn client_attachment_retains_intent_and_commits_only_matching_connection_facts() {
        let fixture = LaunchCheckpointFixture::new();
        let mut service = fixture.open();
        let launch = fixture.services_with_session(&mut service, false);
        service
            .complete_runtime_launch(&launch.receipt.operation_id, 1, 110)
            .unwrap();
        let request = DockerRuntimeClientRequest {
            contract_version: "5.0.0".into(),
            runtime_id: launch.request.runtime_id.clone(),
            project_id: launch.request.project_id.clone(),
            environment_id: launch.receipt.environment_id.clone(),
            public_key: public_key(41),
        };
        for scope in 0..4 {
            let mut invalid = request.clone();
            match scope {
                0 => invalid.runtime_id = Id::new("another-runtime").unwrap(),
                1 => invalid.project_id = Id::new("another-project").unwrap(),
                2 => invalid.environment_id = Id::new("another-environment").unwrap(),
                _ => invalid.public_key = "not-a-public-key".into(),
            }
            assert!(service.prepare_client_attachment(&invalid).is_err());
        }
        let stage = fixture.root.join("docker/docker-runtime-state.json.new");
        fs::create_dir(&stage).unwrap();
        assert!(service.prepare_client_attachment(&request).is_err());
        fs::remove_dir(&stage).unwrap();
        drop(service);
        service = fixture.open();
        let job = service.prepare_client_attachment(&request).unwrap();
        assert!(job.environment.readiness.ssh_endpoint.is_none());
        drop(service);
        service = fixture.open();
        let resumed = service.prepare_client_attachment(&request).unwrap();
        assert_eq!(resumed.environment, job.environment);
        let resources = job.environment.resources.clone();
        let connection = DockerRuntimeClientConnection {
            runtime_id: request.runtime_id.clone(),
            environment_generation: job.environment.environment_generation,
            plan_fingerprint: job.realization.plan_fingerprint.clone(),
            public_key: request.public_key.clone(),
            runtime: CodexRuntimeIdentity {
                primary_container_id: resources.container_ownership.resource_id.clone(),
                installed_path: "/opt/codex".into(),
                release: "test".into(),
                architecture: crate::DockerHostArchitecture::Amd64,
                runtime_digest: job.environment.readiness.app_server_runtime_digest.clone(),
            },
            process: AppServerProcess {
                app_server_instance_id: job.environment.readiness.app_server_instance_id.clone(),
                process_generation: 1,
                primary_container_id: resources.container_ownership.resource_id.clone(),
                socket_path: "/tmp/app-server.sock".into(),
                pid: Some(42),
                running: true,
                runtime_digest: job.environment.readiness.app_server_runtime_digest.clone(),
            },
            ssh: DockerDesktopSshReady {
                endpoint: DockerDesktopSshEndpoint {
                    host_address: "127.0.0.1".into(),
                    host_port: 22022,
                    runtime_user: resources.runtime_user.clone(),
                },
                host_public_key: public_key(42),
                radio_endpoint: None,
            },
            resources,
        };
        for crossed in 0..3 {
            let mut invalid = connection.clone();
            match crossed {
                0 => invalid.public_key = public_key(43),
                1 => {
                    invalid.resources.container_ownership.resource_id =
                        Id::new("foreign-container").unwrap()
                }
                _ => invalid.process.app_server_instance_id = Id::new("foreign-process").unwrap(),
            }
            assert!(
                service
                    .complete_client_attachment(&resumed, invalid)
                    .is_err()
            );
            assert_eq!(
                service.backend.state.environments[&request.environment_id],
                resumed.environment
            );
        }
        service
            .complete_client_attachment(&resumed, connection)
            .unwrap();
        drop(service);
        service = fixture.open();
        let retained = &service.backend.state.environments[&request.environment_id];
        assert!(retained.pending_desktop_public_key.is_none());
        assert_eq!(
            retained.readiness.desktop_authorized_public_key.as_ref(),
            Some(&request.public_key)
        );
        assert_eq!(retained.resources, job.environment.resources);
        let wire =
            serde_json::to_value(DockerControllerAdminRequest::AttachRuntimeClient { request })
                .unwrap();
        assert!(
            serde_json::from_value::<
                spacesuit_core::runtime_control::RuntimeControllerControlRequest,
            >(wire)
            .is_err()
        );
    }

    // I05/I11: every failed query and every possible partial resource retains
    // uncertainty. Only complete successful absence releases the reservation.
    #[test]
    fn i05_cancellation_inspects_partial_resources_and_input_probes_without_effects() {
        for fault in 0..11 {
            let fixture = LaunchCheckpointFixture::new();
            let mut service = fixture.open();
            let job = fixture.admit(&mut service);
            service
                .controller
                .append_runtime_launch_event(
                    &job.receipt.operation_id,
                    1,
                    JournalEvent::Intent {
                        operation_id: job.effect_id("check-inputs").unwrap(),
                        idempotency_key: job.effect_id("check-inputs-key").unwrap(),
                        intent_digest: Digest::of_text("inputs"),
                    },
                    101,
                )
                .unwrap();
            let request = RuntimeOperationRequest {
                contract_version: "5.0.0".into(),
                operation:
                    spacesuit_core::runtime_control::RuntimeOperationKind::CancelRuntimeEnvironment,
                runtime_id: job.request.runtime_id.clone(),
                project_id: job.request.project_id.clone(),
                operation_id: job.receipt.operation_id.clone(),
                idempotency_key: Id::new("cancel").unwrap(),
            };
            service.cancel_native_runtime_launch(&request).unwrap();
            let (cancelled, retained) =
                service.next_runtime_launch_execution(102).unwrap().unwrap();
            assert!(retained.is_none());
            let fail = (fault < 5).then_some(fault);
            let present = (5..10).contains(&fault).then(|| fault - 5);
            let (mut provider, calls) =
                crate::provider::runtime_input_tests::cancellation_inventory_provider(
                    target(),
                    fail,
                    present,
                );
            let observed = provider.observe_runtime_launch_cancellation(&cancelled, None);
            assert_eq!(
                observed,
                if fault == 10 {
                    RuntimeLaunchDisposition::Absent
                } else {
                    RuntimeLaunchDisposition::Uncertain
                }
            );
            assert!(!calls.lock().unwrap().is_empty());
            let settled = service
                .settle_runtime_launch_cancellation(&job.receipt.operation_id, 1, observed)
                .unwrap();
            assert_eq!(settled.disposition, observed);
            assert!(
                service
                    .next_runtime_launch_execution(103)
                    .unwrap()
                    .is_none()
            );
            drop(service);
            let mut service = fixture.open();
            assert_eq!(
                service
                    .cancel_native_runtime_launch(&request)
                    .unwrap()
                    .disposition,
                observed
            );
            assert!(
                service
                    .next_runtime_launch_execution(104)
                    .unwrap()
                    .is_none()
            );
        }
    }

    fn launch_discovery() -> crate::DockerDiscovery {
        let target = target();
        crate::DockerDiscovery {
            runtime: crate::DockerRuntimeIdentity {
                target_fingerprint: target.fingerprint().clone(),
                product: target.product(),
                version: "fixture-engine".into(),
                host_os: crate::DockerHostOperatingSystem::Windows,
                host_architecture: crate::DockerHostArchitecture::Amd64,
                context_id: Id::new(target.context()).unwrap(),
                engine_api: "1.53".into(),
                endpoint_kind: target.endpoint_kind(),
                daemon_mode: crate::DockerDaemonMode::Rootful,
                storage_driver: "overlayfs".into(),
                snapshotter: None,
                nvidia_gpu_support: false,
            },
            target,
        }
    }

    // TC-INT-HOST-CONTROL-001 I01/I15, TC-CON-HOST-CONTROL-003 C07:
    // production preparation consumes a reopened publication, with the native
    // copied source gone. This proves input preparation, not Docker readiness.
    #[test]
    fn i01_runtime_preparation_restores_captured_inputs_and_live_bindings() {
        use spacesuit_core::{
            configuration::ConfigurationDocument,
            environment::Platform,
            projections::{
                AuthenticationCapture, capture_authentication,
                compile_recorded_projection_manifest, prepare_projection_set,
            },
            runtime_control::{
                CreateRuntimeOperation, PreparedProjectPublication, PublicationMode,
            },
        };
        for (copy_auth, has_session) in [(false, false), (false, true), (true, false), (true, true)]
        {
            let fixture = LaunchCheckpointFixture::new();
            let native = fixture.root.join("native");
            fs::create_dir(&native).unwrap();
            fs::write(native.join("seed"), b"captured-file-canary").unwrap();
            let live = fixture.root.join("live");
            fs::create_dir(&live).unwrap();
            let auth = live.join("auth.json");
            fs::write(&auth, b"synthetic-auth-canary").unwrap();
            let mut config = serde_json::json!({
                "schema_version":"1", "project":{"name":"project-1"},
                "workspace":{"mode":"remote", "repository":{"url":"https://example.test/project.git", "ref":"branch:main"}},
                "seed":{"files":[{"source":"seed", "target":"/workspace/canary"}]},
                "authentication":{"codex":{"file":auth}},
                "mounts":{
                    "read_only":[{"source":live, "target":"/workspace/reference"}],
                    "read_write":[{"source":live, "target":"/workspace/shared"}]
                }
            });
            if copy_auth {
                config["authentication"]["codex"]["mode"] = "copy".into();
            }
            let configuration =
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&config).unwrap())
                    .unwrap();
            let manifest = compile_recorded_projection_manifest(
                &configuration,
                Digest::of_text("native-capture"),
                configuration.configuration_digest(),
            )
            .unwrap();
            let mut projections = prepare_projection_set(manifest, &native).unwrap();
            let authentication = if copy_auth {
                let AuthenticationCapture::Available(snapshot) =
                    capture_authentication(projections.authentication.take().unwrap(), None)
                else {
                    panic!("synthetic authentication source must be available");
                };
                Some(snapshot)
            } else {
                None
            };
            let mut publication = PreparedProjectPublication::capture(
                Id::new("runtime-1").unwrap(),
                &configuration,
                Digest::of_text("prepared-fixture-image"),
                Platform::LinuxAmd64,
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
                &projections,
                authentication.as_ref(),
            )
            .unwrap();
            // These synthetic engine paths are metadata only; no Docker call
            // is made by preparation and source availability is a later effect.
            publication
                .resolve_live_sources(|source| {
                    Ok(if source.ends_with("auth.json") {
                        "/engine/live/auth.json".into()
                    } else {
                        "/engine/live".into()
                    })
                })
                .unwrap();
            fs::remove_dir_all(&native).unwrap();
            let mut service = fixture.open();
            let staged = service
                .begin_project_publication(
                    publication
                        .begin_request(Id::new("capture").unwrap(), None)
                        .unwrap(),
                )
                .unwrap();
            publication
                .write_chunks(&staged, |chunk| service.write_project_publication(&chunk))
                .unwrap();
            service
                .commit_project_publication(
                    &publication
                        .commit_request(
                            &staged,
                            Id::new("publish").unwrap(),
                            None,
                            PublicationMode::PublishLatest,
                        )
                        .unwrap(),
                )
                .unwrap();
            let reference = spacesuit_core::workspace::WorkspaceRef::new(
                spacesuit_core::workspace::WorkspaceRefKind::Branch,
                "topic",
            )
            .unwrap();
            let receipt = service
                .admit_native_runtime_launch(
                    RuntimeLaunchRequest {
                        contract_version: "5.0.0".into(),
                        operation: CreateRuntimeOperation::Create,
                        runtime_id: Id::new("runtime-1").unwrap(),
                        project_id: Id::new("project-1").unwrap(),
                        definition_revision: 1,
                        idempotency_key: Id::new("launch").unwrap(),
                        source_ref: Some(reference.clone()),
                        session_public_key: has_session.then(|| public_key(23)),
                        publication_id: None,
                        reconfigure: None,
                    },
                    100,
                )
                .unwrap();
            drop(service);
            let mut service = fixture.open();
            let (job, _) = service
                .runtime_launch_execution(&receipt.operation_id, 101)
                .unwrap();
            let prepared = DockerFoundationProvider::new_for_mounted_engine(target())
                .prepare_runtime_launch(
                    &job,
                    &launch_discovery(),
                    None,
                    None,
                    jiff::Timestamp::from_millisecond(102).unwrap(),
                )
                .unwrap();
            assert!(!native.exists());
            assert_eq!(prepared.request.owner_id, job.request.project_id);
            assert_eq!(prepared.request.environment_id, receipt.environment_id);
            assert_eq!(
                prepared.request.environment_instance_id,
                job.environment_instance_id
            );
            assert_eq!(prepared.request.creation_nonce, receipt.operation_id);
            assert_eq!(
                prepared.request.image.as_str(),
                publication.definition().image_identity.as_str()
            );
            assert_eq!(
                prepared
                    .request
                    .workspace
                    .remote_intent()
                    .unwrap()
                    .requested_ref(),
                Some(&reference)
            );
            assert_eq!(
                prepared.request.runtime_security,
                crate::configured_runtime_security(&configuration, &target()).unwrap()
            );
            assert_eq!(
                prepared.request.network_access,
                DockerNetworkAccess::Unrestricted
            );
            assert!(prepared.request.dev_container_attach.is_none());
            assert_eq!(
                prepared.request.private_control_ingress.is_some(),
                has_session
            );
            let files = &prepared.content.files;
            let seed = files
                .iter()
                .find(|file| file.target_path() == "/workspace/canary")
                .unwrap();
            seed.try_clone_content()
                .unwrap()
                .expose(|bytes| assert_eq!(bytes, b"captured-file-canary"));
            for (target, writable) in [("/workspace/reference", false), ("/workspace/shared", true)]
            {
                let mount = prepared
                    .request
                    .projection_mounts
                    .iter()
                    .find(|mount| mount.target_path() == target)
                    .unwrap();
                assert_eq!(mount.source_path(), Path::new("/engine/live"));
                assert_eq!(mount.writable(), writable);
            }
            if copy_auth {
                prepared
                    .authentication
                    .as_ref()
                    .unwrap()
                    .try_clone_content()
                    .unwrap()
                    .expose(|bytes| assert_eq!(bytes, b"synthetic-auth-canary"));
                assert_eq!(prepared.request.projection_mounts.len(), 2);
            } else {
                assert!(prepared.authentication.is_none());
                let mount = prepared
                    .request
                    .projection_mounts
                    .iter()
                    .find(|mount| mount.source_path() == Path::new("/engine/live/auth.json"))
                    .unwrap();
                assert!(mount.writable());
                assert_eq!(prepared.request.projection_mounts.len(), 3);
            }
            assert_eq!(
                format!("{prepared:?}"),
                "DockerRuntimeLaunchPreparation([PRIVATE])"
            );
            assert_eq!(fs::read(auth).unwrap(), b"synthetic-auth-canary");
        }
    }

    // TC-INT-HOST-CONTROL-001 I03: the production resource phase cannot reach
    // creation before InputsReady is durably accepted. Reopen resumes that
    // exact checkpoint without repeating input/source preparation.
    #[test]
    fn i03_runtime_workspace_waits_for_owner_and_resumes_committed_inputs() {
        use crate::provider::runtime_input_tests::launch_input_provider;
        for accept_checkpoint in [false, true] {
            let fixture = LaunchCheckpointFixture::new();
            let mut service = fixture.open();
            let job = fixture.admit(&mut service);
            let operation = job.receipt.operation_id.clone();
            let definition = job.inputs.load_definition().unwrap();
            let (mut provider, calls) = launch_input_provider(target(), Some(&definition));
            let (mut journal, events) = RuntimeExecutionJournal::from_records(job.journal.clone());
            let (checkpoints, received) = mpsc::sync_channel(1);
            let (reply, acknowledged) = mpsc::sync_channel(1);
            let worker = std::thread::spawn(move || {
                provider.realize_runtime_workspace(
                    &job,
                    None,
                    None,
                    &mut journal,
                    |checkpoint| {
                        checkpoints.send(checkpoint).unwrap();
                        acknowledged.recv_timeout(Duration::from_secs(2)).unwrap()
                    },
                    &mut || jiff::Timestamp::from_millisecond(102).unwrap(),
                )
            });
            // Input availability has one intent, one observation and one
            // terminal record, all committed by the real Controller owner.
            for _ in 0..3 {
                service
                    .commit_runtime_launch_event(
                        &operation,
                        1,
                        events.recv_timeout(Duration::from_secs(2)).unwrap(),
                        102,
                    )
                    .unwrap();
            }
            let checkpoint = match received.recv_timeout(Duration::from_secs(2)) {
                Ok(checkpoint) => checkpoint,
                Err(error) => panic!("checkpoint {error:?}; worker {:?}", worker.join().unwrap()),
            };
            assert!(checkpoint.resources().is_none());
            assert_eq!(calls.lock().unwrap().len(), 5);
            if accept_checkpoint {
                let receipt = service
                    .commit_runtime_launch_checkpoint(checkpoint.clone(), 103)
                    .unwrap();
                assert_eq!(receipt.stage, RuntimeLaunchStage::InputsReady);
                reply.send(Ok(())).unwrap();
                let intent = events.recv_timeout(Duration::from_secs(2)).unwrap();
                assert!(
                    matches!(intent.event(), JournalEvent::Intent { operation_id, .. }
                    if operation_id == &service.controller.runtime_launch_execution(&operation).unwrap().effect_id("ensure-workspace").unwrap())
                );
                intent.reject(HostControlError::backend_failure(false));
            } else {
                reply
                    .send(Err(RuntimeLaunchReason::RuntimeUnavailable))
                    .unwrap();
            }
            assert_eq!(
                worker.join().unwrap().unwrap_err(),
                RuntimeLaunchReason::RuntimeUnavailable
            );
            assert_eq!(calls.lock().unwrap().len(), 5);
            assert!(matches!(
                events.try_recv(),
                Err(mpsc::TryRecvError::Disconnected)
            ));
            drop(service);
            let mut service = fixture.open();
            let (job, retained) = service.runtime_launch_execution(&operation, 104).unwrap();
            if !accept_checkpoint {
                assert!(retained.is_none());
                assert_eq!(job.receipt.stage, RuntimeLaunchStage::Admitted);
                continue;
            }
            assert_eq!(retained.as_ref(), Some(&checkpoint));
            let (mut provider, calls) = launch_input_provider(target(), None);
            let (mut journal, events) = RuntimeExecutionJournal::from_records(job.journal.clone());
            let worker = std::thread::spawn(move || {
                provider.realize_runtime_workspace(
                    &job,
                    retained,
                    None,
                    &mut journal,
                    |_| panic!("retained inputs must not be resolved or committed again"),
                    &mut || jiff::Timestamp::from_millisecond(105).unwrap(),
                )
            });
            let intent = events.recv_timeout(Duration::from_secs(2)).unwrap();
            let expected = service
                .controller
                .runtime_launch_execution(&operation)
                .unwrap()
                .effect_id("ensure-workspace")
                .unwrap();
            assert!(
                matches!(intent.event(), JournalEvent::Intent { operation_id, .. } if operation_id == &expected)
            );
            intent.reject(HostControlError::backend_failure(false));
            assert_eq!(
                worker.join().unwrap().unwrap_err(),
                RuntimeLaunchReason::RuntimeUnavailable
            );
            assert_eq!(
                calls.lock().unwrap().len(),
                2,
                "reopen performs only discovery before the denied creation intent"
            );
        }
    }

    // TC-INT-HOST-CONTROL-001 I03: content/service effects use the same
    // acknowledged journal boundary as resource creation.
    #[test]
    fn i03_runtime_content_is_not_written_after_rejected_intent() {
        use crate::provider::runtime_input_tests::launch_input_provider;
        let fixture = LaunchCheckpointFixture::new();
        let mut service = fixture.open();
        let job = fixture.admit(&mut service);
        let (mut provider, calls) = launch_input_provider(target(), None);
        let prepared = provider
            .prepare_runtime_launch(
                &job,
                &launch_discovery(),
                None,
                None,
                jiff::Timestamp::from_millisecond(102).unwrap(),
            )
            .unwrap();
        let resources = fixture.resources(&fixture.inputs(&job));
        let expected = job.effect_id("materialize-files").unwrap();
        let (mut journal, events) = RuntimeExecutionJournal::from_records(job.journal.clone());
        let worker = std::thread::spawn(move || {
            provider.materialize_launch_inputs(
                &mut journal,
                &resources,
                &[],
                prepared.content,
                &mut |step, _| job.effect_id(step),
                &mut || jiff::Timestamp::from_millisecond(102).unwrap().to_string(),
            )
        });
        let intent = events.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(
            matches!(intent.event(), JournalEvent::Intent {operation_id, ..} if operation_id == &expected)
        );
        let rejection = HostControlError::backend_failure(false);
        intent.reject(rejection.clone());
        assert_eq!(worker.join().unwrap().unwrap_err(), rejection);
        assert!(
            calls.lock().unwrap().is_empty(),
            "no Docker write before durable intent"
        );
        assert!(matches!(
            events.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn i03_interrupted_app_server_start_inspects_before_settlement_or_new_effects() {
        use spacesuit_core::host_control::{ProviderDisposition, TerminalDisposition};
        struct ObservedService {
            runtime: crate::CodexRuntimeIdentity,
            process: AppServerProcess,
            calls: usize,
        }
        impl Provider for ObservedService {
            type Request = DockerFoundationRequest;
            type Response = DockerFoundationResponse;
            fn invoke(
                &mut self,
                request: ProviderRequest<Self::Request>,
            ) -> Result<ProviderResponse<Self::Response>, ProviderFailure> {
                self.calls += 1;
                let payload = match request.payload {
                    DockerFoundationRequest::InspectCodex(_) => {
                        DockerFoundationResponse::CodexRuntime(self.runtime.clone())
                    }
                    DockerFoundationRequest::InspectAppServer(request) => {
                        assert_eq!(request.process_generation, 7);
                        DockerFoundationResponse::AppServer(self.process.clone())
                    }
                    _ => panic!("service recovery must inspect before a new provider effect"),
                };
                Ok(ProviderResponse {
                    operation_id: request.operation_id,
                    idempotency_key: request.idempotency_key,
                    status: ProviderStatus::Succeeded,
                    receipt_digest: Some(Digest::of_text("observed")),
                    payload,
                })
            }
        }
        // TC-INT-HOST-CONTROL-001 I03: reopen an unfinished owned start and
        // reconcile actual provider observations through the real state owner.
        for (observation, prior_terminal) in [
            (None, None),
            (Some(ProviderDisposition::Partial), None),
            (
                Some(ProviderDisposition::Partial),
                Some(TerminalDisposition::Partial),
            ),
            (Some(ProviderDisposition::Succeeded), None),
        ] {
            for state in ["running", "absent", "starting"] {
                let fixture = LaunchCheckpointFixture::new();
                let mut service = fixture.open();
                let job = fixture.admit(&mut service);
                let resources = fixture.resources(&fixture.inputs(&job));
                let operation = job.receipt.operation_id.clone();
                let start = job.effect_id("start-app-server-generation-7").unwrap();
                let instance = Id::new(format!("app-server-{}", resources.environment_id)).unwrap();
                service
                    .controller
                    .append_runtime_launch_event(
                        &operation,
                        1,
                        JournalEvent::Intent {
                            operation_id: start.clone(),
                            idempotency_key: Id::new(format!("{start}-key")).unwrap(),
                            intent_digest: crate::app_server_start_intent(
                                &resources.environment_id,
                                &instance,
                                7,
                                &Digest::of_text("previous-codex-package"),
                            )
                            .unwrap(),
                        },
                        102,
                    )
                    .unwrap();
                if let Some(disposition) = observation {
                    service
                        .controller
                        .append_runtime_launch_event(
                            &operation,
                            1,
                            JournalEvent::ProviderObserved {
                                operation_id: start.clone(),
                                disposition,
                                receipt_digest: (disposition == ProviderDisposition::Succeeded)
                                    .then(|| Digest::of_text("original-start-result")),
                            },
                            103,
                        )
                        .unwrap();
                }
                if let Some(disposition) = prior_terminal {
                    service
                        .controller
                        .append_runtime_launch_event(
                            &operation,
                            1,
                            JournalEvent::Terminal {
                                operation_id: start.clone(),
                                disposition,
                            },
                            103,
                        )
                        .unwrap();
                }
                drop(service);
                let mut service = fixture.open();
                let job = service
                    .controller
                    .runtime_launch_execution(&operation)
                    .unwrap();
                let runtime = crate::CodexRuntimeIdentity {
                    primary_container_id: resources.container_ownership.resource_id.clone(),
                    installed_path: "/opt/spacesuit/codex/bin/codex".into(),
                    release: "fixture-updated".into(),
                    architecture: crate::DockerHostArchitecture::Amd64,
                    runtime_digest: Digest::of_text("updated-codex-package"),
                };
                let mut provider = ObservedService {
                    process: AppServerProcess {
                        app_server_instance_id: instance,
                        primary_container_id: resources.container_ownership.resource_id.clone(),
                        process_generation: 7,
                        socket_path: "/tmp/spacesuit-app-server/recovery-7.sock".into(),
                        pid: (state != "absent").then_some(41),
                        running: state == "running",
                        runtime_digest: runtime.runtime_digest.clone(),
                    },
                    runtime,
                    calls: 0,
                };
                let (mut journal, events) =
                    RuntimeExecutionJournal::from_records(job.journal.clone());
                let runtime = crate::inspect_codex_for_launch(&mut provider, &resources).unwrap();
                let worker = std::thread::spawn(move || {
                    let mut clock = || "2026-09-27T00:00:00Z".to_owned();
                    let (process, known) = crate::reconcile_app_server_for_launch(
                        &mut provider,
                        &mut journal,
                        &resources,
                        &runtime.runtime_digest,
                        None,
                        &mut clock,
                    )?;
                    assert_eq!(known, Some(7));
                    assert_eq!(provider.calls, 2);
                    let mut starts = 0;
                    crate::reuse_or_start_app_server(
                        &mut starts,
                        process.clone(),
                        known,
                        |_| Ok::<_, HostControlError>(()),
                        |starts, generation| {
                            *starts += 1;
                            assert_eq!(generation, 8);
                            Ok(AppServerProcess {
                                running: true,
                                pid: Some(42),
                                process_generation: generation,
                                ..process
                            })
                        },
                    )?;
                    journal.append(
                        &clock(),
                        JournalEvent::Intent {
                            operation_id: job.effect_id("register-project")?,
                            idempotency_key: job.effect_id("register-project-key")?,
                            intent_digest: Digest::of_text("next-effect"),
                        },
                    )?;
                    Ok::<_, HostControlError>(starts)
                });
                loop {
                    match events.recv_timeout(Duration::from_secs(2)) {
                        Ok(event) => service
                            .commit_runtime_launch_event(&operation, 1, event, 104)
                            .unwrap(),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(error) => panic!("recovery stopped making progress: {error}"),
                    }
                }
                let result = worker.join().unwrap();
                if state == "starting" {
                    assert_eq!(
                        result.unwrap_err().code,
                        HostControlError::partial_state().code
                    );
                } else {
                    assert_eq!(result.unwrap(), usize::from(state == "absent"));
                }
                drop(service);
                let service = fixture.open();
                let reopened = service
                    .controller
                    .runtime_launch_execution(&operation)
                    .unwrap();
                let terminal =
                    reopened
                        .journal
                        .iter()
                        .rev()
                        .find_map(|record| match &record.event {
                            JournalEvent::Terminal {
                                operation_id,
                                disposition,
                            } if operation_id == &start => Some(*disposition),
                            _ => None,
                        });
                assert_eq!(
                    terminal,
                    if prior_terminal.is_some() {
                        prior_terminal
                    } else if observation == Some(ProviderDisposition::Succeeded)
                        || state == "running"
                    {
                        Some(TerminalDisposition::Succeeded)
                    } else if state == "absent" {
                        Some(TerminalDisposition::Failed)
                    } else {
                        None
                    }
                );
            }
        }
    }

    // TC-SEC-HOST-CONTROL-001 S05; TC-CON-HOST-CONTROL-003 C09:
    // preparation is scoped to the admitted
    // project, target and deadline, before a provider operation is possible.
    #[test]
    fn s05_runtime_preparation_rejects_crossed_scope_and_expired_work() {
        let fixture = LaunchCheckpointFixture::new();
        let mut service = fixture.open();
        let mut job = fixture.admit(&mut service);
        let mut provider = DockerFoundationProvider::new_for_mounted_engine(target());
        let now = jiff::Timestamp::from_millisecond(102).unwrap();
        let prepared = provider
            .prepare_runtime_launch(&job, &launch_discovery(), None, None, now)
            .unwrap();
        let mut retained = DockerRuntimeLaunchCheckpoint::inputs(
            &job,
            prepared.plan.fingerprint().clone(),
            prepared.request.image.digest(),
            prepared.request.workspace.local_plan().unwrap().clone(),
        );
        provider
            .prepare_runtime_launch(&job, &launch_discovery(), Some(&retained), None, now)
            .unwrap();
        retained.image_identity = Digest::of_text("different-image");
        assert_eq!(
            provider
                .prepare_runtime_launch(&job, &launch_discovery(), Some(&retained), None, now)
                .unwrap_err(),
            RuntimeLaunchReason::OwnershipMismatch,
        );
        let mut discovery = launch_discovery();
        discovery.target =
            DockerTarget::new(DockerProduct::DockerDesktop, "another-engine").unwrap();
        assert_eq!(
            provider
                .prepare_runtime_launch(&job, &discovery, None, None, now)
                .unwrap_err(),
            RuntimeLaunchReason::OwnershipMismatch
        );
        assert_eq!(
            provider
                .prepare_runtime_launch(
                    &job,
                    &launch_discovery(),
                    None,
                    None,
                    jiff::Timestamp::from_millisecond(job.deadline_ms as i64).unwrap()
                )
                .unwrap_err(),
            RuntimeLaunchReason::RuntimeUnavailable
        );
        job.request.project_id = Id::new("different-project").unwrap();
        assert_eq!(
            provider
                .prepare_runtime_launch(&job, &launch_discovery(), None, None, now)
                .unwrap_err(),
            RuntimeLaunchReason::OwnershipMismatch
        );
    }

    // I08: worker facts, core completion and backend pruning survive either
    // store failing without another Docker call or loss of the project.
    #[test]
    fn i08_runtime_deletion_reconciles_metadata_and_rejects_foreign_receipts() {
        use spacesuit_core::host_control::{
            JournalEvent, ProviderDisposition, TerminalDisposition,
        };
        use spacesuit_core::operations::{DurabilityScope, OperationScope};
        for boundary in 0..3 {
            let fixture = LaunchCheckpointFixture::new();
            let mut service = fixture.open();
            let launch = fixture.services_with_session(&mut service, false);
            service
                .complete_runtime_launch(&launch.receipt.operation_id, 1, 110)
                .unwrap();
            let environment = service
                .controller
                .environment(&launch.receipt.environment_id)
                .unwrap();
            let request = RuntimeControllerRequest {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
                operation: RuntimeControllerOperation::DeleteEnvironment,
                runtime_id: launch.request.runtime_id.clone(),
                project_id: Some(launch.request.project_id.clone()),
                environment_id: environment.environment_id.clone(),
                profile_generation: Some(environment.profile_generation),
                expected_environment_generation: Some(environment.environment_generation),
                idempotency_key: Id::new("remove-runtime").unwrap(),
                retain_state: Some(false),
            };
            let scopes = vec![
                DurabilityScope::Compute,
                DurabilityScope::Workspace,
                DurabilityScope::CodexSession,
                DurabilityScope::Engine,
            ];
            let before_preview =
                fs::read(fixture.root.join("controller/controller-state.json")).unwrap();
            let description = service
                .describe_runtime_environment(
                    &request.runtime_id,
                    &launch.request.project_id,
                    &request.environment_id,
                )
                .unwrap();
            assert_eq!(description.resources.environment_id, request.environment_id);
            assert_eq!(description.resources.owner_id, launch.request.project_id);
            assert_eq!(
                description.resources.container_ownership,
                environment.ownership
            );
            for (runtime, project, selected) in [
                (
                    Id::new("other-runtime").unwrap(),
                    launch.request.project_id.clone(),
                    request.environment_id.clone(),
                ),
                (
                    request.runtime_id.clone(),
                    Id::new("other-project").unwrap(),
                    request.environment_id.clone(),
                ),
                (
                    request.runtime_id.clone(),
                    launch.request.project_id.clone(),
                    Id::new("other-environment").unwrap(),
                ),
            ] {
                assert!(
                    service
                        .describe_runtime_environment(&runtime, &project, &selected)
                        .is_err()
                );
            }
            let DockerControllerAdminResponse::RuntimeRemovalPreview { fence, preview, .. } =
                service
                    .preview_runtime_removal(
                        spacesuit_core::operations::DestructiveOperation::Remove,
                        &request.runtime_id,
                        &launch.request.project_id,
                        &request.environment_id,
                        scopes.clone(),
                    )
                    .unwrap()
            else {
                panic!("expected removal preview")
            };
            assert_eq!(
                fence.unwrap().environment_generation,
                environment.environment_generation
            );
            assert_eq!(
                preview.scope,
                OperationScope::Environment {
                    project_id: launch.request.project_id.clone(),
                    environment_id: request.environment_id.clone(),
                }
            );
            assert!(!preview.candidates.is_empty());
            assert_eq!(
                preview.selected_candidates().count(),
                preview.candidates.len()
            );
            assert!(
                service
                    .preview_runtime_removal(
                        spacesuit_core::operations::DestructiveOperation::Remove,
                        &request.runtime_id,
                        &Id::new("other-project").unwrap(),
                        &request.environment_id,
                        scopes.clone()
                    )
                    .is_err()
            );
            assert!(
                service
                    .preview_runtime_removal(
                        spacesuit_core::operations::DestructiveOperation::Remove,
                        &request.runtime_id,
                        &launch.request.project_id,
                        &Id::new("unknown-environment").unwrap(),
                        scopes.clone()
                    )
                    .is_err()
            );
            assert_eq!(
                fs::read(fixture.root.join("controller/controller-state.json")).unwrap(),
                before_preview
            );
            assert!(fixture.fake.lock().unwrap().calls.is_empty());
            assert_eq!(
                service.handle(request.clone()).unwrap().outcome,
                RuntimeControllerOutcome::Pending
            );
            assert!(
                service
                    .recover_next_environment(&mut None)
                    .unwrap()
                    .is_none()
            );
            let (job, resources) = service.next_runtime_delete_execution().unwrap().unwrap();
            let receipt = DockerCleanupReceipt {
                destructive_authorization_id: request.idempotency_key.clone(),
                authorized_scopes: [
                    DockerCleanupScope::Compute,
                    DockerCleanupScope::Workspace,
                    DockerCleanupScope::CodexSession,
                ]
                .into_iter()
                .collect(),
                target_fingerprint: resources.target_fingerprint.clone(),
                owner_id: resources.owner_id.clone(),
                environment_id: resources.environment_id.clone(),
                workspace_id: resources.workspace_id.clone(),
                creation_nonce: resources.creation_nonce.clone(),
                removed_resources: crate::resource_observations(&resources)
                    .unwrap()
                    .into_iter()
                    .map(|resource| resource.recorded_ownership)
                    .collect(),
            };
            let before = fs::read(fixture.root.join("controller/controller-state.json")).unwrap();
            for mutation in 0..4 {
                let mut foreign = receipt.clone();
                match mutation {
                    0 => foreign.destructive_authorization_id = Id::new("other-request").unwrap(),
                    1 => foreign.creation_nonce = Id::new("other-creation").unwrap(),
                    2 => {
                        foreign.removed_resources.pop();
                    }
                    _ => foreign
                        .removed_resources
                        .push(foreign.removed_resources[0].clone()),
                }
                assert!(service.complete_runtime_delete(&job, &foreign).is_err());
                assert_eq!(
                    fs::read(fixture.root.join("controller/controller-state.json")).unwrap(),
                    before
                );
            }
            let digest = Digest::of_json(&serde_json::to_value(&receipt).unwrap()).unwrap();
            let effect = Id::new(format!("{}-remove", job.operation_id)).unwrap();
            for event in [
                JournalEvent::Intent {
                    operation_id: effect.clone(),
                    idempotency_key: Id::new(format!("{effect}-key")).unwrap(),
                    intent_digest: Digest::of_text("exact-removal"),
                },
                JournalEvent::ProviderObserved {
                    operation_id: effect.clone(),
                    disposition: ProviderDisposition::Succeeded,
                    receipt_digest: Some(digest),
                },
                JournalEvent::Terminal {
                    operation_id: effect,
                    disposition: TerminalDisposition::Succeeded,
                },
            ] {
                service
                    .controller
                    .append_runtime_delete_event(&job.operation_id, event, 111)
                    .unwrap();
            }
            let fault = match boundary {
                1 => Some(fixture.root.join("controller/controller-state.json.new")),
                2 => Some(service.backend.store.state_path.with_extension("json.new")),
                _ => None,
            };
            if let Some(path) = &fault {
                fs::create_dir(path).unwrap();
                assert!(service.complete_runtime_delete(&job, &receipt).is_err());
                assert_eq!(service.backend.state.environments.len(), 1);
                assert_eq!(
                    service
                        .controller
                        .environment(&request.environment_id)
                        .is_some(),
                    boundary == 1
                );
                fs::remove_dir(path).unwrap();
                drop(service);
                service = fixture.open();
            }
            if boundary != 2 {
                assert_eq!(
                    service
                        .complete_runtime_delete(&job, &receipt)
                        .unwrap()
                        .outcome,
                    RuntimeControllerOutcome::Deleted
                );
            }
            assert!(service.backend.state.environments.is_empty());
            assert!(service.backend.state.realizations.is_empty());
            assert!(service.backend.state.launches.is_empty());
            assert!(
                service
                    .capability_snapshot()
                    .unwrap()
                    .environments
                    .is_empty()
            );
            assert!(
                service
                    .controller
                    .published_project_revision(&launch.request.project_id)
                    .is_some()
            );
            let deleted = service.handle(request.clone()).unwrap();
            assert_eq!(deleted.outcome, RuntimeControllerOutcome::Deleted);
            let DockerControllerAdminResponse::RuntimeRemovalPreview { fence, preview, .. } =
                service
                    .preview_runtime_removal(
                        spacesuit_core::operations::DestructiveOperation::Remove,
                        &request.runtime_id,
                        &launch.request.project_id,
                        &request.environment_id,
                        scopes.clone(),
                    )
                    .unwrap()
            else {
                panic!("expected completed removal preview")
            };
            assert!(fence.is_none());
            assert!(preview.candidates.is_empty());
            assert!(
                service
                    .preview_runtime_removal(
                        spacesuit_core::operations::DestructiveOperation::Remove,
                        &request.runtime_id,
                        &Id::new("other-project").unwrap(),
                        &request.environment_id,
                        scopes
                    )
                    .is_err()
            );
            drop(service);
            let mut reopened = fixture.open();
            assert_eq!(reopened.handle(request).unwrap(), deleted);
            assert!(reopened.next_runtime_delete_execution().unwrap().is_none());
            assert!(fixture.fake.lock().unwrap().calls.is_empty());
        }
    }

    // TC-INT-HOST-CONTROL-001 I03; TC-CON-HOST-CONTROL-003 C08:
    // the real owner stores reopen across either side of the backend/core commit.
    #[test]
    fn i03_launch_checkpoints_reopen_exact_source_and_resources() {
        let fixture = LaunchCheckpointFixture::new();
        let mut service = fixture.open();
        let job = fixture.admit(&mut service);
        let input = fixture.inputs(&job);
        let operation = job.receipt.operation_id.clone();
        let resources = fixture.resources(&input);
        let realized = input.clone().with_resources(resources.clone());
        assert_eq!(
            service.commit_runtime_launch_checkpoint(realized.clone(), 102),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        assert!(service.backend.state.launches.is_empty());
        let committed = service
            .commit_runtime_launch_checkpoint(input.clone(), 102)
            .unwrap();
        assert_eq!(committed.stage, RuntimeLaunchStage::InputsReady);
        assert_eq!(
            service
                .commit_runtime_launch_checkpoint(input.clone(), 103)
                .unwrap(),
            committed
        );
        drop(service);
        let mut service = fixture.open();
        let (reopened, retained) = service.runtime_launch_execution(&operation, 104).unwrap();
        assert_eq!(reopened.receipt, committed);
        assert_eq!(retained.unwrap(), input);

        let effect = reopened.effect_id("ensure-workspace").unwrap();
        for event in [
            JournalEvent::Intent {
                operation_id: effect.clone(),
                idempotency_key: reopened.effect_id("ensure-workspace-key").unwrap(),
                intent_digest: Digest::of_text("ensure"),
            },
            JournalEvent::Terminal {
                operation_id: effect,
                disposition: spacesuit_core::host_control::TerminalDisposition::Succeeded,
            },
        ] {
            service
                .controller
                .append_runtime_launch_event(&operation, 1, event, 105)
                .unwrap();
        }
        let before = fs::read(&service.backend.store.state_path).unwrap();
        for mutation in 0..7 {
            let mut invalid = realized.clone();
            let resources = invalid.resources.as_mut().unwrap();
            match mutation {
                0 => resources.owner_id = Id::new("other-project").unwrap(),
                1 => resources.creation_nonce = Id::new("other-creation").unwrap(),
                2 => resources.target_fingerprint = Digest::of_text("other-engine"),
                3 => resources.image = ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap(),
                4 => resources.volume_ownership.as_mut().unwrap().owner_id = Id::new("other-project").unwrap(),
                5 => invalid.workspace = serde_json::from_value(serde_json::json!({
                    "workspaceId":"runtime-workspace", "runtimePath":"/workspace", "creation":{"mode":"local-only","initialBranch":"changed"},
                    "durability":"durable", "pushPolicy":"disabled-until-user-configures"
                })).unwrap(),
                _ => invalid.plan_fingerprint = Digest::of_text("changed-plan"),
            }
            assert!(
                service
                    .commit_runtime_launch_checkpoint(invalid, 106)
                    .is_err()
            );
            assert_eq!(fs::read(&service.backend.store.state_path).unwrap(), before);
        }
        // Backend commits, then the core state replacement fails. Restart must
        // finish the same checkpoint before returning a job to the executor.
        let core_stage = fixture.root.join("controller/controller-state.json.new");
        fs::create_dir(&core_stage).unwrap();
        assert_eq!(
            service.commit_runtime_launch_checkpoint(realized.clone(), 107),
            Err(RuntimeLaunchReason::RuntimeUnavailable)
        );
        assert_eq!(
            service.backend.state.launches.get(&operation),
            Some(&realized)
        );
        fs::remove_dir(&core_stage).unwrap();
        drop(service);
        let mut service = fixture.open();
        let (reopened, retained) = service.runtime_launch_execution(&operation, 108).unwrap();
        assert_eq!(reopened.receipt.stage, RuntimeLaunchStage::ResourcesReady);
        assert_eq!(
            retained
                .as_ref()
                .and_then(DockerRuntimeLaunchCheckpoint::resources),
            Some(&resources)
        );
        assert_eq!(
            service
                .commit_runtime_launch_checkpoint(realized, 109)
                .unwrap(),
            reopened.receipt
        );
        let selected = service.next_runtime_launch_execution(110).unwrap().unwrap();
        assert_eq!(selected.0.receipt, reopened.receipt);
        let mut readiness = readiness(&resources, 1);
        readiness.desktop_authorized_public_key = None;
        readiness.radio_authorized_public_key = job.request.session_public_key.clone();
        // Updating installed Codex does not invalidate the already running service.
        let runtime = CodexRuntimeIdentity {
            primary_container_id: resources.container_ownership.resource_id.clone(),
            installed_path: "/usr/local/bin/codex".into(),
            release: "0.116.0".into(),
            architecture: crate::DockerHostArchitecture::Amd64,
            runtime_digest: Digest::of_text("updated-codex-runtime"),
        };
        let services = selected.1.unwrap().with_services(readiness, runtime);
        let before_services = fs::read(&service.backend.store.state_path).unwrap();
        for mutation in 0..3 {
            let mut invalid = services.clone();
            let readiness = invalid.readiness.as_mut().unwrap();
            match mutation {
                0 => readiness.radio_authorized_public_key = Some(public_key(29)),
                1 => readiness.ssh_host_public_key = job.request.session_public_key.clone(),
                _ => readiness.desktop_authorized_public_key = Some(public_key(31)),
            }
            assert!(
                service
                    .commit_runtime_launch_checkpoint(invalid, 111)
                    .is_err()
            );
            assert_eq!(
                fs::read(&service.backend.store.state_path).unwrap(),
                before_services
            );
        }
        fs::create_dir(&core_stage).unwrap();
        assert_eq!(
            service.commit_runtime_launch_checkpoint(services.clone(), 112),
            Err(RuntimeLaunchReason::RuntimeUnavailable)
        );
        fs::remove_dir(&core_stage).unwrap();
        drop(service);
        let mut service = fixture.open();
        let (reopened, retained) = service.runtime_launch_execution(&operation, 113).unwrap();
        assert_eq!(retained, Some(services.clone()));
        assert_eq!(reopened.receipt.stage, RuntimeLaunchStage::ServicesReady);
        let endpoint = reopened.receipt.session_endpoint.as_ref().unwrap();
        assert_eq!(endpoint.user, resources.runtime_user.as_str());
        assert_eq!(endpoint.environment_generation, 1);
        let readiness = services.readiness.as_ref().unwrap();
        assert_eq!(
            endpoint.app_server_instance_id,
            readiness.app_server_instance_id
        );
        assert_eq!(
            endpoint.app_server_process_generation,
            readiness.app_server_process_generation
        );
        assert_eq!(endpoint.plan_fingerprint, services.plan_fingerprint);
        let runtime = services.codex_runtime.as_ref().unwrap();
        assert_eq!(endpoint.codex_release, runtime.release);
        assert_eq!(endpoint.codex_runtime_digest, runtime.runtime_digest);
        endpoint.validate().unwrap();
        assert_eq!(
            endpoint.container_id,
            resources.container_ownership.resource_id
        );
        assert_eq!(
            endpoint.network_id,
            resources.network_ownership.as_ref().unwrap().resource_id
        );
        assert_eq!(
            endpoint.port,
            PrivateControlIngress::radio_hub_ssh()
                .unwrap()
                .environment_port
        );
        assert_eq!(
            &endpoint.host_public_key,
            services
                .readiness
                .as_ref()
                .unwrap()
                .ssh_host_public_key
                .as_ref()
                .unwrap()
        );
        // Missing backend identity cannot be guessed from the core stage.
        let mut missing = service.backend.state.clone();
        missing.launches.clear();
        service.backend.store.save(&missing).unwrap();
        drop(service);
        let mut service = fixture.open();
        assert!(matches!(
            service.runtime_launch_execution(&operation, 114),
            Err(RuntimeLaunchReason::OwnershipMismatch)
        ));
        assert!(
            service
                .next_runtime_launch_execution(115)
                .unwrap()
                .is_none()
        );
        let failed = service
            .admit_native_runtime_launch(job.request, 116)
            .unwrap();
        assert_eq!(failed.stage, RuntimeLaunchStage::Uncertain);
        assert_eq!(failed.reason, Some(RuntimeLaunchReason::OwnershipMismatch));
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
    }

    // TC-INT-HOST-CONTROL-001 I03; TC-CON-HOST-CONTROL-003 C08:
    // completion commits observed facts without repeating provider work, even
    // when either cross-store write loses its acknowledgement.
    #[test]
    fn i03_launch_completion_reopens_without_engine_calls_or_duplicate_registration() {
        for (boundary, has_session) in
            (0..4).flat_map(|boundary| [true, false].map(|has_session| (boundary, has_session)))
        {
            let fixture = LaunchCheckpointFixture::new();
            let mut service = fixture.open();
            let job = fixture.services_with_session(&mut service, has_session);
            let operation = &job.receipt.operation_id;
            let core_path = fixture.root.join("controller/controller-state.json");
            let before: serde_json::Value =
                serde_json::from_slice(&fs::read(&core_path).unwrap()).unwrap();
            assert_eq!(
                service.complete_runtime_launch(operation, 2, 106),
                Err(RuntimeLaunchReason::OperationConflict)
            );
            let core_stage = fixture.root.join("controller/controller-state.json.new");
            if boundary == 1 {
                // Backend registration persisted, core registration did not.
                fs::create_dir(&core_stage).unwrap();
                assert_eq!(
                    service.complete_runtime_launch(operation, 1, 107),
                    Err(RuntimeLaunchReason::RuntimeUnavailable)
                );
                assert_eq!(service.backend.state.environments.len(), 1);
                fs::remove_dir(&core_stage).unwrap();
                drop(service);
                service = fixture.open();
            }
            let completed = if boundary == 1 {
                assert!(
                    service
                        .next_runtime_launch_execution(108)
                        .unwrap()
                        .is_none()
                );
                service
                    .admit_native_runtime_launch(job.request.clone(), 108)
                    .unwrap()
            } else {
                service.complete_runtime_launch(operation, 1, 108).unwrap()
            };
            assert_eq!(completed.stage, RuntimeLaunchStage::Completed);
            completed.validate_for_session(has_session).unwrap();
            assert_eq!(completed.session_endpoint.is_some(), has_session);
            assert_eq!(completed.environment_id, job.receipt.environment_id);
            assert_eq!(service.backend.state.environments.len(), 1);
            assert_eq!(service.backend.state.realizations.len(), 1);
            assert_eq!(service.capability_snapshot().unwrap().environments.len(), 1);
            if boundary >= 2 {
                // Reproduce the last write window: registration exists in both
                // stores, backend Completed exists, core receipt/reference
                // transfer still contains its preceding committed state.
                let mut interrupted: serde_json::Value =
                    serde_json::from_slice(&fs::read(&core_path).unwrap()).unwrap();
                for field in ["runtimeLaunches", "publications"] {
                    assert!(before[field].is_object());
                    interrupted[field] = before[field].clone();
                }
                fs::write(&core_path, serde_json::to_vec(&interrupted).unwrap()).unwrap();
            }
            drop(service);
            let mut service = fixture.open();
            let now = if boundary == 3 { job.deadline_ms } else { 109 };
            assert!(
                service
                    .next_runtime_launch_execution(now)
                    .unwrap()
                    .is_none()
            );
            let recovered = service
                .admit_native_runtime_launch(job.request.clone(), now)
                .unwrap();
            if boundary == 3 {
                assert_eq!(recovered.stage, RuntimeLaunchStage::FailedRetained);
                assert_eq!(
                    recovered.reason,
                    Some(RuntimeLaunchReason::RuntimeUnavailable)
                );
                drop(service);
                service = fixture.open();
                assert_eq!(
                    service
                        .admit_native_runtime_launch(job.request, now + 1)
                        .unwrap(),
                    recovered
                );
                assert!(
                    service
                        .next_runtime_launch_execution(now + 1)
                        .unwrap()
                        .is_none()
                );
            } else {
                assert_eq!(recovered, completed);
            }
            assert!(fixture.fake.lock().unwrap().calls.is_empty());
        }
    }

    // TC-INT-HOST-CONTROL-001 I03: a failed backend acknowledgement cannot
    // authorize progress or allow stale memory to overwrite a possibly saved plan.
    #[test]
    fn i03_backend_checkpoint_write_failure_requires_reopen() {
        let fixture = LaunchCheckpointFixture::new();
        let mut service = fixture.open();
        let job = fixture.admit(&mut service);
        let input = fixture.inputs(&job);
        let stage = service.backend.store.state_path.with_extension("json.new");
        fs::create_dir(&stage).unwrap();
        assert_eq!(
            service.commit_runtime_launch_checkpoint(input.clone(), 102),
            Err(RuntimeLaunchReason::RuntimeUnavailable)
        );
        fs::remove_dir(stage).unwrap();
        assert!(
            service
                .commit_runtime_launch_checkpoint(input.clone(), 103)
                .is_err()
        );
        assert_eq!(
            service
                .controller
                .runtime_launch_execution(&job.receipt.operation_id)
                .unwrap()
                .receipt
                .stage,
            RuntimeLaunchStage::Admitted
        );
        drop(service);

        let service = fixture.open();
        let mut next = service.backend.state.clone();
        next.launches
            .insert(job.receipt.operation_id.clone(), input.clone());
        assert!(
            service
                .backend
                .store
                .save_with_directory_sync(&next, |_| Err(HostControlError::backend_failure(false)))
                .is_err()
        );
        let persisted = fs::read(&service.backend.store.state_path).unwrap();
        assert!(service.backend.store.save(&service.backend.state).is_err());
        assert_eq!(
            fs::read(&service.backend.store.state_path).unwrap(),
            persisted
        );
        drop(service);

        let mut service = fixture.open();
        let (reopened, retained) = service
            .runtime_launch_execution(&job.receipt.operation_id, 104)
            .unwrap();
        assert_eq!(reopened.receipt.stage, RuntimeLaunchStage::InputsReady);
        assert_eq!(retained, Some(input));
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
    }

    fn realization(
        target: &DockerTarget,
        resources: &DockerResourceSet,
    ) -> DockerRuntimeRealization {
        DockerRuntimeRealization {
            contract_version: DOCKER_RUNTIME_REALIZATION_VERSION.to_owned(),
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            profile_id: Id::new("profile-1").unwrap(),
            profile_generation: 1,
            target_fingerprint: target.fingerprint().clone(),
            plan_fingerprint: Digest::of_text("resolved-project-plan-1"),
            resource_set_fingerprint: DockerRuntimeRealization::fingerprint_imported_resources(
                resources,
            )
            .unwrap(),
        }
    }

    fn profile(
        target: &DockerTarget,
        resources: &DockerResourceSet,
    ) -> RegisteredEnvironmentProfile {
        let realization = realization(target, resources);
        RegisteredEnvironmentProfile {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            profile_id: realization.profile_id.clone(),
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            generation: 1,
            backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND).unwrap(),
            realization_digest: realization.digest().unwrap(),
            project_quota: RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            },
        }
    }

    fn unregistration_fences(
        profile_id: &str,
        profile_generation: u64,
        environment_generation: u64,
    ) -> DockerControllerUnregistrationFences {
        DockerControllerUnregistrationFences {
            previous: None,
            current: DockerControllerEnvironmentFence {
                profile_id: Id::new(profile_id).unwrap(),
                profile_generation,
                environment_generation,
            },
        }
    }

    #[test]
    fn realization_is_exactly_bound_to_profile_target_and_resources() {
        let target = target();
        let resources = fake_resources(&target, false);
        let profile = profile(&target, &resources);
        assert!(
            realization(&target, &resources)
                .validate_for(&profile, &target)
                .is_ok()
        );

        let mut changed = realization(&target, &resources);
        changed.resource_set_fingerprint = Digest::of_text("other-resources");
        assert!(changed.validate_for(&profile, &target).is_err());
    }

    #[test]
    fn controller_admin_quota_query_has_a_closed_typed_wire_contract() {
        assert_eq!(
            serde_json::to_value(DockerControllerAdminRequest::QueryInstallationQuota {}).unwrap(),
            serde_json::json!({"kind": "query-installation-quota"})
        );
        let quota = RuntimeControllerQuota {
            max_environments: 9,
            max_running_environments: 5,
        };
        let encoded =
            serde_json::to_value(DockerControllerAdminResponse::InstallationQuota { quota })
                .unwrap();
        assert_eq!(
            encoded,
            serde_json::json!({
                "kind": "installation-quota",
                "quota": {
                    "maxEnvironments": 9,
                    "maxRunningEnvironments": 5
                }
            })
        );
        let decoded: DockerControllerAdminResponse = serde_json::from_value(encoded).unwrap();
        assert!(matches!(
            decoded,
            DockerControllerAdminResponse::InstallationQuota { quota: decoded } if decoded == quota
        ));
    }

    #[test]
    fn retained_readiness_refreshes_only_a_verified_loopback_ssh_endpoint() {
        let target = target();
        let resources = fake_resources(&target, true);
        let original = readiness(&resources, 4);
        let mut ssh = DockerDesktopSshReady {
            endpoint: original.ssh_endpoint.clone().unwrap(),
            radio_endpoint: None,
            host_public_key: original.ssh_host_public_key.clone().unwrap(),
        };
        ssh.endpoint.host_port = original.ssh_endpoint.as_ref().unwrap().host_port + 1;

        let restored = original.restored(&resources, 5, &ssh).unwrap();
        assert_eq!(restored.app_server_process_generation, 5);
        assert_eq!(restored.ssh_endpoint.as_ref(), Some(&ssh.endpoint));
        assert_eq!(restored.ssh_host_public_key, original.ssh_host_public_key);

        let mut widened = ssh.clone();
        widened.endpoint.host_address = "0.0.0.0".to_owned();
        assert!(original.restored(&resources, 5, &widened).is_err());

        let mut changed_identity = ssh;
        changed_identity.host_public_key = public_key(9);
        assert!(original.restored(&resources, 5, &changed_identity).is_err());
    }

    // I01/I07: readiness without an attached client preserves a running
    // app-server across reconciliation without creating SSH credentials/routes.
    #[test]
    fn i01_native_readiness_recovers_without_unrequested_ssh() {
        let fixture = LaunchCheckpointFixture::new();
        let mut service = fixture.open();
        let mut resources = fake_resources(&target(), true);
        resources.private_control_ingress = None;
        let existing = readiness(&resources, 1);
        let process = fake_app_server(
            &existing.app_server_request(resources.clone(), 1).unwrap(),
            true,
        );
        let ready =
            DockerEnvironmentReadinessRegistration::for_runtime(&process, None, None).unwrap();
        ready.validate_for_resources(&resources).unwrap();
        let encoded = serde_json::to_value(&ready).unwrap();
        assert!(encoded.get("sshEndpoint").is_none());
        assert!(encoded.get("sshHostPublicKey").is_none());
        assert_eq!(
            serde_json::from_value::<DockerEnvironmentReadinessRegistration>(encoded).unwrap(),
            ready
        );
        for mutation in 0..4 {
            let mut crossed = ready.clone();
            match mutation {
                0 => crossed.ssh_endpoint = existing.ssh_endpoint.clone(),
                1 => crossed.ssh_host_public_key = existing.ssh_host_public_key.clone(),
                2 => {
                    crossed.radio_authorized_public_key =
                        existing.radio_authorized_public_key.clone()
                }
                _ => {
                    crossed.desktop_authorized_public_key =
                        existing.desktop_authorized_public_key.clone()
                }
            }
            assert!(crossed.validate().is_err());
        }
        {
            let mut fake = fixture.fake.lock().unwrap();
            fake.environments
                .insert(resources.environment_id.clone(), resources.clone());
            fake.app_servers
                .insert(resources.environment_id.clone(), process.clone());
        }
        let profile = profile(&target(), &resources);
        let observation = observation_request(&profile, &resources.environment_id).unwrap();
        let restored = service
            .backend
            .effects()
            .restore_registered_readiness(&observation, &resources, &ready, 1, 1)
            .unwrap();
        assert_eq!(restored, ready);
        assert_eq!(fixture.fake.lock().unwrap().calls, ["inspect-app"]);
    }

    #[test]
    fn imported_resource_fingerprint_ignores_only_primary_lifecycle_observations() {
        let target = target();
        let resources = fake_resources(&target, false);
        let fingerprint =
            DockerRuntimeRealization::fingerprint_imported_resources(&resources).unwrap();

        let mut lifecycle_changed = resources.clone();
        lifecycle_changed.running = true;
        lifecycle_changed.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
        assert_eq!(
            DockerRuntimeRealization::fingerprint_imported_resources(&lifecycle_changed).unwrap(),
            fingerprint
        );

        let mut policy_changed = resources.clone();
        policy_changed.network_access = DockerNetworkAccess::Isolated;
        assert_ne!(
            DockerRuntimeRealization::fingerprint_imported_resources(&policy_changed).unwrap(),
            fingerprint
        );
        let mut ownership_changed = resources;
        ownership_changed.container_ownership.resource_id =
            Id::new("different-owned-container").unwrap();
        assert_ne!(
            DockerRuntimeRealization::fingerprint_imported_resources(&ownership_changed).unwrap(),
            fingerprint
        );
    }

    #[test]
    fn private_engine_fingerprint_tracks_ownership_independently_of_running_state() {
        let target = target();
        let mut resources = fake_resources(&target, false);
        let private_proof = |name: &str| OwnershipProof {
            owner_id: resources.owner_id.clone(),
            resource_id: Id::new(name).unwrap(),
            provider_id: resources.container_ownership.provider_id.clone(),
            creation_nonce: resources.creation_nonce.clone(),
            receipt_digest: Digest::of_text(name),
        };
        resources.private_engine = Some(DockerPrivateEngineResources {
            plan: DockerPrivateEnginePlan::docker_desktop_rootless_dind(
                ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap(),
                "overlay2",
                None,
            )
            .unwrap(),
            durability: DockerEngineDurability::Durable,
            container_name: "private-engine-default".to_owned(),
            state_volume_name: "private-engine-state-default".to_owned(),
            socket_volume_name: "private-engine-socket-default".to_owned(),
            container_ownership: private_proof("private-engine-default"),
            state_volume_ownership: private_proof("private-engine-state-default"),
            socket_volume_ownership: private_proof("private-engine-socket-default"),
            running: false,
        });

        let fingerprint =
            DockerRuntimeRealization::fingerprint_imported_resources(&resources).unwrap();
        resources.private_engine.as_mut().unwrap().running = true;
        assert_eq!(
            DockerRuntimeRealization::fingerprint_imported_resources(&resources).unwrap(),
            fingerprint
        );
        resources
            .private_engine
            .as_mut()
            .unwrap()
            .state_volume_ownership
            .resource_id = Id::new("another-engine-state").unwrap();
        assert_ne!(
            DockerRuntimeRealization::fingerprint_imported_resources(&resources).unwrap(),
            fingerprint
        );
    }

    #[test]
    fn realization_accepts_the_exact_provisioned_security_mount_and_gpu_configuration() {
        let target = target();
        let mut resources = fake_resources(&target, false);
        resources.network_access = DockerNetworkAccess::Isolated;
        resources.gpus.push(DockerGpuIntent {
            grant_id: Id::new("project-gpu-1").unwrap(),
            vendor: DockerGpuVendor::Nvidia,
            selection: DockerGpuSelection::All,
            functions: BTreeSet::from([DockerGpuFunction::Compute]),
        });
        resources
            .projection_mounts
            .push(DockerProjectionMountRecord {
                projection_id: Id::new("project-context-1").unwrap(),
                target_claim_id_digest: Digest::of_text("context-target"),
                source_path_digest: Digest::of_text("context-source"),
                target_path: "/workspace/.spacesuit-context-unique.md".to_owned(),
                writable: false,
            });
        let realization = realization(&target, &resources);
        let profile = profile(&target, &resources);
        assert!(realization.validate_for(&profile, &target).is_ok());
        assert!(realization.accepts_resources(&resources));

        let mut changed_after_registration = resources;
        changed_after_registration.gpus[0]
            .functions
            .insert(DockerGpuFunction::Utility);
        assert!(!realization.accepts_resources(&changed_after_registration));
    }

    #[test]
    fn runtime_request_cannot_smuggle_provider_options() {
        let request = serde_json::json!({
            "kind": "runtime",
            "request": {
                "contractVersion": "1.0.0",
                "operation": "observe-environment",
                "runtimeId": "runtime-1",
                "environmentId": "env-project-1",
                "idempotencyKey": "observe-1",
                "image": "arbitrary:latest"
            }
        });
        assert!(
            serde_json::from_value::<
                spacesuit_core::runtime_control::RuntimeControllerControlRequest,
            >(request,)
            .is_err()
        );
    }

    #[test]
    fn system_stack_isolates_engine_authority_in_the_optional_controller() {
        let compose: serde_yaml_ng::Value = serde_yaml_ng::from_str(include_str!(
            "../../../images/system/spacesuit-system.compose.yaml"
        ))
        .unwrap();
        let services = compose["services"].as_mapping().unwrap();
        let hub = &services["radio-hub"];
        let controller = &services["runtime-controller"];

        assert_eq!(controller["profiles"][0].as_str(), Some("remote-lifecycle"));
        assert_eq!(controller["network_mode"].as_str(), Some("none"));
        let controller_volumes = serde_json::to_string(&controller["volumes"]).unwrap();
        let hub_volumes = serde_json::to_string(&hub["volumes"]).unwrap();
        assert!(controller_volumes.contains("SPACESUIT_ENGINE_SOCKET"));
        assert!(!hub_volumes.contains("SPACESUIT_ENGINE_SOCKET"));
        assert!(hub_volumes.contains("runtime-controller-control"));
    }

    #[derive(Default)]
    struct FakeDockerState {
        calls: Vec<&'static str>,
        environments: BTreeMap<Id, DockerResourceSet>,
        app_servers: BTreeMap<Id, AppServerProcess>,
        fail_next_inspect: bool,
        fail_next_ssh: bool,
        ssh_failures_remaining: usize,
        uncertain_before_next_start: bool,
        uncertain_after_next_start: bool,
        fresh_absence_error: bool,
        fresh_partial_resources: BTreeSet<&'static str>,
        fresh_absence_requests: Vec<(Id, Id)>,
    }

    struct FakeDockerLifecycle {
        state: Arc<Mutex<FakeDockerState>>,
    }

    impl DockerLifecycle for FakeDockerLifecycle {
        fn discover_app_server(
            &mut self,
            resources: &DockerResourceSet,
            instance_id: &Id,
            runtime_digest: &Digest,
        ) -> Result<Option<AppServerProcess>, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("inspect-app");
            let process = state.app_servers.get(&resources.environment_id).cloned();
            if process.as_ref().is_some_and(|process| {
                process.primary_container_id != resources.container_ownership.resource_id
                    || process.app_server_instance_id != *instance_id
                    || process.runtime_digest != *runtime_digest
            }) {
                return Err(ProviderFailure {
                    retryable: false,
                    may_have_mutated: false,
                });
            }
            Ok(process.filter(|process| process.running))
        }

        fn observe_cleanup_resources(
            &mut self,
            resources: &DockerResourceSet,
        ) -> Result<DockerResourceSet, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("cleanup-observe");
            if state.fresh_absence_error {
                return Err(ProviderFailure {
                    retryable: true,
                    may_have_mutated: false,
                });
            }
            match state.environments.get(&resources.environment_id) {
                Some(observed)
                    if DockerRuntimeRealization::fingerprint_imported_resources(observed)
                        .unwrap()
                        == DockerRuntimeRealization::fingerprint_imported_resources(resources)
                            .unwrap() =>
                {
                    Ok(observed.clone())
                }
                Some(_) => Err(ProviderFailure {
                    retryable: false,
                    may_have_mutated: false,
                }),
                None => {
                    let mut absent = resources.clone();
                    absent.running = false;
                    Ok(absent)
                }
            }
        }
        fn fresh_resources_absent(
            &mut self,
            project: &Id,
            environment: &Id,
        ) -> Result<bool, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("fresh-absence");
            state
                .fresh_absence_requests
                .push((project.clone(), environment.clone()));
            if state.fresh_absence_error {
                return Err(ProviderFailure {
                    retryable: true,
                    may_have_mutated: false,
                });
            }
            Ok(!state.environments.contains_key(environment)
                && state.fresh_partial_resources.is_empty())
        }
        fn invoke(
            &mut self,
            request: ProviderRequest<DockerFoundationRequest>,
        ) -> Result<ProviderResponse<DockerFoundationResponse>, ProviderFailure> {
            let ProviderRequest {
                operation_id,
                idempotency_key,
                payload,
                ..
            } = request;
            let mut state = self.state.lock().unwrap();
            let mut status = ProviderStatus::Succeeded;
            let payload = match payload {
                DockerFoundationRequest::Inspect(recorded) => {
                    state.calls.push("inspect");
                    let observed = state
                        .environments
                        .get(&recorded.environment_id)
                        .cloned()
                        .unwrap_or_else(|| {
                            status = ProviderStatus::Failed;
                            recorded.clone()
                        });
                    let mut normalized_recorded = recorded;
                    normalized_recorded.compute_instance_id = observed.compute_instance_id.clone();
                    normalized_recorded.running = observed.running;
                    if let (Some(recorded), Some(observed)) = (
                        normalized_recorded.private_engine.as_mut(),
                        observed.private_engine.as_ref(),
                    ) {
                        recorded.running = observed.running;
                    }
                    if observed != normalized_recorded || state.fail_next_inspect {
                        state.fail_next_inspect = false;
                        status = ProviderStatus::Failed;
                    }
                    DockerFoundationResponse::Workspace(Box::new(observed))
                }
                DockerFoundationRequest::Start(mut recorded) => {
                    state.calls.push("start");
                    assert_eq!(
                        state.environments.get(&recorded.environment_id),
                        Some(&recorded)
                    );
                    if state.uncertain_before_next_start {
                        state.uncertain_before_next_start = false;
                        return Err(ProviderFailure {
                            retryable: true,
                            may_have_mutated: true,
                        });
                    }
                    recorded.running = true;
                    state
                        .environments
                        .insert(recorded.environment_id.clone(), recorded.clone());
                    if state.uncertain_after_next_start {
                        state.uncertain_after_next_start = false;
                        return Err(ProviderFailure {
                            retryable: true,
                            may_have_mutated: true,
                        });
                    }
                    DockerFoundationResponse::Workspace(Box::new(recorded))
                }
                DockerFoundationRequest::Stop(mut recorded) => {
                    state.calls.push("stop");
                    assert_eq!(
                        state.environments.get(&recorded.environment_id),
                        Some(&recorded)
                    );
                    recorded.running = false;
                    state
                        .environments
                        .insert(recorded.environment_id.clone(), recorded.clone());
                    state.app_servers.remove(&recorded.environment_id);
                    DockerFoundationResponse::Workspace(Box::new(recorded))
                }
                DockerFoundationRequest::InspectAppServer(request) => {
                    state.calls.push("inspect-app");
                    if let Some(process) = state.app_servers.get(&request.resources.environment_id)
                    {
                        DockerFoundationResponse::AppServer(process.clone())
                    } else {
                        DockerFoundationResponse::AppServer(fake_app_server(&request, false))
                    }
                }
                DockerFoundationRequest::StartAppServer(request) => {
                    state.calls.push("start-app");
                    assert_eq!(
                        state.environments.get(&request.resources.environment_id),
                        Some(&request.resources)
                    );
                    let process = fake_app_server(&request, true);
                    state
                        .app_servers
                        .insert(request.resources.environment_id.clone(), process.clone());
                    DockerFoundationResponse::AppServer(process)
                }
                _ => panic!("runtime backend emitted an unapproved Docker operation"),
            };
            Ok(ProviderResponse {
                operation_id,
                idempotency_key,
                status,
                receipt_digest: Some(Digest::of_text("fake-docker-receipt")),
                payload,
            })
        }

        fn restore_environment_ssh(
            &mut self,
            resources: &DockerResourceSet,
            process: &AppServerProcess,
            readiness: &DockerEnvironmentReadinessRegistration,
            _environment_generation: u64,
        ) -> Result<DockerDesktopSshReady, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("restore-ssh");
            assert_eq!(
                state.environments.get(&resources.environment_id),
                Some(resources)
            );
            assert_eq!(
                state.app_servers.get(&resources.environment_id),
                Some(process)
            );
            if state.fail_next_ssh || state.ssh_failures_remaining > 0 {
                state.fail_next_ssh = false;
                state.ssh_failures_remaining = state.ssh_failures_remaining.saturating_sub(1);
                return Err(ProviderFailure {
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            Ok(DockerDesktopSshReady {
                endpoint: readiness.ssh_endpoint.clone().unwrap(),
                radio_endpoint: None,
                host_public_key: readiness.ssh_host_public_key.clone().unwrap(),
            })
        }
    }

    struct FreshFixture {
        root: PathBuf,
        service: DockerRuntimeControllerService,
        fake: Arc<Mutex<FakeDockerState>>,
        claim: FreshClaim,
        _wait: spacesuit_core::runtime_control::FreshWaitLease,
    }

    impl FreshFixture {
        fn new() -> Self {
            use spacesuit_core::runtime_control::{
                CreateFreshOperation, CreateFreshRequest, FreshTemplateCapability,
            };
            let root = std::env::temp_dir().join(format!(
                "spacesuit-docker-fresh-{}-{}",
                std::process::id(),
                jiff::Timestamp::now().as_nanosecond()
            ));
            fs::create_dir_all(&root).unwrap();
            let fake = Arc::new(Mutex::new(FakeDockerState::default()));
            let quota = RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            };
            let runtime = Id::new("runtime-1").unwrap();
            let host = Id::new("host-1").unwrap();
            let mut service = DockerRuntimeControllerService {
                controller: RuntimeController::open(
                    root.join("controller"),
                    runtime.clone(),
                    quota,
                )
                .unwrap(),
                backend: DockerRuntimeBackend::open_with_provider(
                    root.join("docker"),
                    target(),
                    Box::new(FakeDockerLifecycle {
                        state: Arc::clone(&fake),
                    }),
                )
                .unwrap(),
            };
            service
                .register_fresh_host(FreshHostRegistration {
                    contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                    runtime_id: runtime.clone(),
                    host_id: host.clone(),
                    host_generation: 1,
                    target_fingerprint: target().fingerprint().clone(),
                    templates: vec![FreshTemplateCapability {
                        project_id: Id::new("project-1").unwrap(),
                        template_id: Id::new("template-1").unwrap(),
                        template_revision: Digest::of_text("fresh-template"),
                        project_quota: quota,
                        configured_ref: None,
                    }],
                })
                .unwrap();
            let wait = service.begin_fresh_wait(&runtime, &host, 1).unwrap();
            service
                .handle_remote(
                    RuntimeControllerRemoteRequest::CreateFresh(CreateFreshRequest {
                        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                        operation: CreateFreshOperation::CreateFreshEnvironment,
                        runtime_id: runtime.clone(),
                        host_id: host.clone(),
                        host_generation: 1,
                        project_id: Id::new("project-1").unwrap(),
                        template_id: Id::new("template-1").unwrap(),
                        template_revision: Digest::of_text("fresh-template"),
                        idempotency_key: Id::new("fresh-create").unwrap(),
                        source_ref: None,
                    }),
                    100,
                )
                .unwrap();
            let claim = service
                .claim_fresh_launch(&runtime, &host, 1)
                .unwrap()
                .unwrap();
            Self {
                root,
                service,
                fake,
                claim,
                _wait: wait,
            }
        }

        fn reopen(&mut self) {
            let quota = self.service.installation_quota();
            // Drop the original store's exclusive owner before reopening it.
            self.service.controller = RuntimeController::open(
                self.root.join("closed-controller"),
                Id::new("runtime-1").unwrap(),
                quota,
            )
            .unwrap();
            self.service = DockerRuntimeControllerService {
                controller: RuntimeController::open(
                    self.root.join("controller"),
                    Id::new("runtime-1").unwrap(),
                    self.service.installation_quota(),
                )
                .unwrap(),
                backend: DockerRuntimeBackend::open_with_provider(
                    self.root.join("docker"),
                    target(),
                    Box::new(FakeDockerLifecycle {
                        state: Arc::clone(&self.fake),
                    }),
                )
                .unwrap(),
            };
        }

        fn imported_resources(&self) -> DockerFreshEnvironmentImport {
            let mut resources = fake_resources_for(
                &target(),
                self.claim.environment_id.as_str(),
                "fresh-nonce",
                true,
            );
            resources.environment_instance_id = self.claim.environment_instance_id.clone();
            let readiness = readiness(&resources, 1);
            let process = fake_app_server(
                &readiness.app_server_request(resources.clone(), 1).unwrap(),
                true,
            );
            let mut fake = self.fake.lock().unwrap();
            fake.environments
                .insert(resources.environment_id.clone(), resources.clone());
            fake.app_servers
                .insert(resources.environment_id.clone(), process);
            DockerFreshEnvironmentImport {
                profile: profile(&target(), &resources),
                realization: realization(&target(), &resources),
                environment_generation: 1,
                readiness,
                resources: Box::new(resources),
            }
        }

        fn finish(
            &mut self,
            import: DockerFreshEnvironmentImport,
        ) -> Result<FreshReceipt, HostControlError> {
            self.service.complete_fresh_launch(
                self.claim.fence(),
                DockerFreshHostResult::Created {
                    import: Box::new(import),
                },
            )
        }
    }

    impl Drop for FreshFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    // TC-CON-HOST-CONTROL-002: native callers supply facts, not profile counters.
    #[test]
    fn registration_inspection_waits_for_owner_and_preserves_completion_replay() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let fence = fixture.claim.fence();
        fixture.fake.lock().unwrap().calls.clear();
        assert!(
            fixture
                .service
                .prepare_fresh_environment_import(&fence, &import)
                .unwrap()
                .is_none()
        );
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fixture.fake),
        };
        let observed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .inspect_import(&import)
        .unwrap();
        assert!(
            fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(fixture.service.backend.state.environments.is_empty());
        assert_eq!(
            fixture.fake.lock().unwrap().calls,
            ["inspect", "inspect-app"]
        );
        fixture.fake.lock().unwrap().calls.clear();
        let receipt = fixture
            .service
            .complete_fresh_environment_import(&fence, import.clone(), observed)
            .unwrap();
        assert_eq!(
            receipt.outcome,
            spacesuit_core::runtime_control::FreshOutcome::Created
        );
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        fixture.reopen();
        assert_eq!(
            fixture
                .service
                .prepare_fresh_environment_import(&fence, &import)
                .unwrap(),
            Some(receipt)
        );
        let before = fixture.service.capability_snapshot().unwrap();
        let prepared = fixture
            .service
            .prepare_reconciled_environment(
                Digest::of_text("updated-native-plan"),
                import.profile.project_quota,
                import.environment_generation,
                import.readiness.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        assert_eq!(prepared.profile.generation, import.profile.generation + 1);
        assert_eq!(fixture.service.capability_snapshot().unwrap(), before);
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        let observed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .inspect_import(&prepared)
        .unwrap();
        fixture.fake.lock().unwrap().calls.clear();
        fixture
            .service
            .complete_environment_import(prepared.clone(), observed)
            .unwrap();
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        fixture.reopen();
        let current = fixture.service.capability_snapshot().unwrap();
        assert_eq!(
            current.environments[0].profile_generation,
            prepared.profile.generation
        );
        assert_eq!(
            current.environments[0].environment_generation,
            before.environments[0].environment_generation
        );
        assert_eq!(
            fixture.fake.lock().unwrap().environments[&prepared.resources.environment_id],
            *prepared.resources
        );
    }

    #[test]
    fn registration_inspection_rejects_missing_readiness_and_foreign_completion() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let prepared = fixture
            .service
            .prepare_environment_import(
                import.profile,
                import.realization,
                import.environment_generation,
                import.readiness,
                *import.resources,
            )
            .unwrap();
        let before = fs::read(fixture.root.join("docker/docker-runtime-state.json")).unwrap();
        let core = fixture.service.capability_snapshot().unwrap();
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fixture.fake),
        };
        fixture.fake.lock().unwrap().app_servers.clear();
        assert!(
            RetainedDockerEffects {
                provider: &mut provider
            }
            .inspect_import(&prepared)
            .is_err()
        );
        let mut foreign = *prepared.resources.clone();
        foreign.container_ownership.resource_id = Id::new("other-container").unwrap();
        assert!(
            fixture
                .service
                .complete_environment_import(prepared, foreign)
                .is_err()
        );
        assert_eq!(
            fs::read(fixture.root.join("docker/docker-runtime-state.json")).unwrap(),
            before
        );
        assert_eq!(fixture.service.capability_snapshot().unwrap(), core);
    }

    #[test]
    fn reconcile_owns_revisions_and_recovers_backend_first_commits() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let reconcile = |service: &mut DockerRuntimeControllerService, plan: &str| {
            service
                .reconcile_environment(
                    Digest::of_text(plan),
                    import.profile.project_quota,
                    1,
                    import.readiness.clone(),
                    *import.resources.clone(),
                )
                .unwrap()
        };
        assert_eq!(
            reconcile(&mut fixture.service, "resolved-project-plan-1"),
            import.profile
        );
        let changed = reconcile(&mut fixture.service, "new-observation");
        assert_eq!(changed.generation, 2);
        assert_eq!(changed.profile_id, import.profile.profile_id);
        assert_eq!(reconcile(&mut fixture.service, "new-observation"), changed);

        // Crash after the provider's durable write but before core publication.
        let mut realization = import.realization.clone();
        realization.profile_generation = 3;
        realization.plan_fingerprint = Digest::of_text("interrupted-observation");
        let pending = RegisteredEnvironmentProfile {
            generation: 3,
            realization_digest: realization.digest().unwrap(),
            ..changed
        };
        fixture
            .service
            .backend
            .import_environment(
                &pending,
                realization,
                1,
                import.readiness.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        fixture.reopen();
        let recovered = reconcile(&mut fixture.service, "latest-observation");
        assert_eq!(recovered.generation, 4);
        assert_eq!(recovered.profile_id, import.profile.profile_id);
        fixture.reopen();
        assert_eq!(
            reconcile(&mut fixture.service, "latest-observation"),
            recovered
        );
        assert_eq!(
            fixture.service.capability_snapshot().unwrap().environments[0].profile_generation,
            4
        );
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| matches!(*call, "inspect" | "inspect-app"))
        );
        let mut stop = request(
            RuntimeControllerOperation::StopEnvironment,
            "original-stop",
            Some(1),
        );
        stop.environment_id = import.resources.environment_id.clone();
        stop.profile_generation = Some(4);
        let receipt = fixture.service.handle(stop.clone()).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::StoppedRetained);
        let mut stopped = *import.resources.clone();
        stopped.running = false;
        fixture
            .service
            .reconcile_environment(
                Digest::of_text("after-stop"),
                import.profile.project_quota,
                1,
                import.readiness.clone(),
                stopped,
            )
            .unwrap();
        fixture.reopen();
        assert_eq!(fixture.service.handle(stop).unwrap(), receipt);
        assert_eq!(
            fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .filter(|call| **call == "stop")
                .count(),
            1
        );
    }

    #[test]
    fn reconcile_recovers_initial_import_without_requiring_native_identity_or_old_process() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        // A backend-only initial write has an older, non-derived profile ID.
        fixture.service.controller = RuntimeController::open(
            fixture.root.join("empty-controller"),
            import.profile.runtime_id.clone(),
            import.profile.project_quota,
        )
        .unwrap();
        let mut changed = import.clone();
        changed.environment_generation = 2;
        changed.readiness.app_server_process_generation = 2;
        let process = fake_app_server(
            &changed
                .readiness
                .app_server_request(*changed.resources.clone(), 2)
                .unwrap(),
            true,
        );
        fixture
            .fake
            .lock()
            .unwrap()
            .app_servers
            .insert(changed.resources.environment_id.clone(), process);
        let result = fixture
            .service
            .reconcile_environment(
                Digest::of_text("current-plan"),
                changed.profile.project_quota,
                2,
                changed.readiness.clone(),
                *changed.resources.clone(),
            )
            .unwrap();
        assert_eq!(result.profile_id, import.profile.profile_id);
        assert_eq!(result.generation, 2);
        let environment = &fixture.service.capability_snapshot().unwrap().environments[0];
        assert_eq!(
            (
                environment.environment_generation,
                environment.app_server_process_generation
            ),
            (2, 2)
        );
        // A connection with old native logical generations observes the same process.
        assert_eq!(
            fixture
                .service
                .reconcile_environment(
                    Digest::of_text("current-plan"),
                    changed.profile.project_quota,
                    1,
                    changed.readiness,
                    *changed.resources
                )
                .unwrap(),
            result
        );
    }

    #[test]
    fn reconciliation_refreshes_independently_stale_environment_and_process_records() {
        let (root, mut service, fake) = recovery_fixture(true);
        let restarted = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-before-local-reconnect",
                Some(1),
            ))
            .unwrap();
        assert_eq!(restarted.environment_generation, Some(2));
        assert_eq!(restarted.app_server_process_generation, Some(4));
        let retained = service.backend.state.environments[&restarted.environment_id].clone();
        let original_resources = fake.lock().unwrap().environments.clone();

        for (local_generation, process_generation, expected_generation) in
            [(1, 5, 2), (3, 6, 3), (1, 3, 3)]
        {
            let mut current = retained.readiness.clone();
            current.app_server_process_generation = process_generation;
            let process = fake_app_server(
                &current
                    .app_server_request(retained.resources.clone(), process_generation)
                    .unwrap(),
                true,
            );
            fake.lock()
                .unwrap()
                .app_servers
                .insert(restarted.environment_id.clone(), process.clone());
            fake.lock().unwrap().calls.clear();
            let imported = service
                .reconcile_environment(
                    Digest::of_text("current-local-plan"),
                    RuntimeControllerQuota {
                        max_environments: 2,
                        max_running_environments: 2,
                    },
                    local_generation,
                    current.clone(),
                    retained.resources.clone(),
                )
                .unwrap();
            let capability = &service.capability_snapshot().unwrap().environments[0];
            assert_eq!(capability.environment_generation, expected_generation);
            assert_eq!(capability.app_server_process_generation, process_generation);
            assert_eq!(fake.lock().unwrap().environments, original_resources);
            assert_eq!(
                fake.lock().unwrap().app_servers[&restarted.environment_id],
                process
            );
            assert!(
                fake.lock()
                    .unwrap()
                    .calls
                    .iter()
                    .all(|call| { matches!(*call, "inspect" | "inspect-app") })
            );
            assert_eq!(
                service
                    .reconcile_environment(
                        Digest::of_text("current-local-plan"),
                        imported.project_quota,
                        local_generation,
                        current,
                        retained.resources.clone(),
                    )
                    .unwrap(),
                imported
            );
        }
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retired_inventory_cannot_reauthorize_an_old_lifecycle_request() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        fixture
            .service
            .release_environment(
                &import.profile.runtime_id,
                &import.profile.project_id,
                &import.resources.environment_id,
                1,
                &import.resources,
            )
            .unwrap();
        fixture.reopen();
        assert!(
            fixture
                .service
                .import_environment(
                    import.profile.clone(),
                    import.realization.clone(),
                    1,
                    import.readiness.clone(),
                    *import.resources.clone()
                )
                .is_err()
        );
        let current = fixture
            .service
            .reconcile_environment(
                import.realization.plan_fingerprint.clone(),
                import.profile.project_quota,
                1,
                import.readiness.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        assert_eq!(current.generation, 2);
        let mut stale = request(
            RuntimeControllerOperation::StopEnvironment,
            "stale-before-release",
            Some(1),
        );
        stale.environment_id = import.resources.environment_id.clone();
        let receipt = fixture.service.handle(stale).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| *call != "stop")
        );
        assert!(
            fixture.fake.lock().unwrap().environments[&import.resources.environment_id].running
        );
    }

    #[test]
    fn local_readiness_repair_changes_only_the_controller_inventory_revision() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let original_resources = fixture.fake.lock().unwrap().environments.clone();
        let original_processes = fixture.fake.lock().unwrap().app_servers.clone();
        let mut repaired = import.readiness.clone();
        repaired.desktop_authorized_public_key = Some(public_key(8));
        repaired.radio_authorized_public_key = Some(public_key(9));
        repaired.ssh_host_public_key = Some(public_key(10));
        let result = fixture
            .service
            .reconcile_environment(
                import.realization.plan_fingerprint.clone(),
                import.profile.project_quota,
                1,
                repaired.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        assert_eq!(result.generation, 2);
        assert_eq!(
            fixture.service.backend.state.environments[&import.resources.environment_id].readiness,
            repaired
        );
        assert_eq!(
            fixture.fake.lock().unwrap().environments,
            original_resources
        );
        assert_eq!(fixture.fake.lock().unwrap().app_servers, original_processes);
        assert_eq!(
            fixture
                .service
                .reconcile_environment(
                    import.realization.plan_fingerprint,
                    import.profile.project_quota,
                    1,
                    repaired,
                    *import.resources
                )
                .unwrap(),
            result
        );
    }

    #[test]
    fn reconcile_rejects_pending_mutation_and_foreign_facts_without_writes() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        // An admitted Fresh claim can only finish through its original completion.
        assert!(
            fixture
                .service
                .reconcile_environment(
                    import.realization.plan_fingerprint.clone(),
                    import.profile.project_quota,
                    1,
                    import.readiness.clone(),
                    *import.resources.clone()
                )
                .is_err()
        );
        assert!(fixture.service.backend.state.environments.is_empty());
        fixture.finish(import.clone()).unwrap();
        let paths = [
            fixture.root.join("controller/controller-state.json"),
            fixture.root.join("docker/docker-runtime-state.json"),
        ];
        let before = paths.each_ref().map(|path| fs::read(path).unwrap());
        for crossing in ["owner", "target", "container", "generation", "quota"] {
            let mut resources = *import.resources.clone();
            let mut generation = 1;
            let mut quota = import.profile.project_quota;
            match crossing {
                "owner" => resources.owner_id = Id::new("foreign-project").unwrap(),
                "target" => resources.target_fingerprint = Digest::of_text("foreign-engine"),
                "container" => {
                    resources.container_ownership.resource_id =
                        Id::new("foreign-container").unwrap()
                }
                "generation" => generation = 0,
                "quota" => quota.max_environments = 3,
                _ => unreachable!(),
            }
            assert!(
                fixture
                    .service
                    .reconcile_environment(
                        Digest::of_text("new-plan"),
                        quota,
                        generation,
                        import.readiness.clone(),
                        resources
                    )
                    .is_err(),
                "{crossing}"
            );
            assert_eq!(
                paths.each_ref().map(|path| fs::read(path).unwrap()),
                before,
                "{crossing}"
            );
        }
    }

    #[test]
    fn release_selects_controller_revisions_and_preserves_exact_ownership_after_interruption() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let mut realization = import.realization.clone();
        realization.profile_generation = 2;
        realization.plan_fingerprint = Digest::of_text("interrupted");
        let profile = RegisteredEnvironmentProfile {
            generation: 2,
            realization_digest: realization.digest().unwrap(),
            ..import.profile.clone()
        };
        fixture
            .service
            .backend
            .import_environment(
                &profile,
                realization,
                1,
                import.readiness.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        let release = |service: &mut DockerRuntimeControllerService,
                       resources: &DockerResourceSet| {
            service.release_environment(
                &import.profile.runtime_id,
                &resources.owner_id,
                &resources.environment_id,
                1,
                resources,
            )
        };
        let mut crossed = *import.resources.clone();
        crossed.container_ownership.resource_id = Id::new("foreign-container").unwrap();
        assert!(release(&mut fixture.service, &crossed).is_err());
        // Crash in release after removing backend data. The remaining core proof
        // still excludes a crossed instance; no cached profile counter is needed.
        fixture
            .service
            .backend
            .unregister_environment(
                &profile.runtime_id,
                &profile.project_id,
                &import.resources.environment_id,
                &profile.profile_id,
                2,
                1,
            )
            .unwrap();
        fixture.reopen();
        assert!(release(&mut fixture.service, &crossed).is_err());
        assert!(release(&mut fixture.service, &import.resources).unwrap());
        fixture.reopen();
        assert!(!release(&mut fixture.service, &import.resources).unwrap());
        assert!(
            fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .environments
                .contains_key(&import.resources.environment_id)
        );
    }

    #[test]
    fn release_retired_compute_requires_the_retained_data_lineage() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let mut replacement = *import.resources.clone();
        replacement.container_ownership.resource_id = Id::new("replacement-compute").unwrap();
        let release = |service: &mut DockerRuntimeControllerService,
                       resources: &DockerResourceSet,
                       generation| {
            service.release_environment(
                &import.profile.runtime_id,
                &resources.owner_id,
                &resources.environment_id,
                generation,
                resources,
            )
        };
        assert!(release(&mut fixture.service, &replacement, 1).is_err());
        assert!(release(&mut fixture.service, &replacement, 3).is_err());
        let mut foreign = replacement.clone();
        foreign.volume_ownership.as_mut().unwrap().resource_id = Id::new("foreign-data").unwrap();
        assert!(release(&mut fixture.service, &foreign, 2).is_err());
        assert!(release(&mut fixture.service, &replacement, 2).unwrap());
        assert!(
            fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .environments
                .contains_key(&import.resources.environment_id)
        );
    }

    #[test]
    fn release_replaced_primary_storage_preserves_lineage_and_exact_volume_fences() {
        for (workspace_volume, codex_volume) in [(false, false), (false, true), (true, false)] {
            let mut fixture = FreshFixture::new();
            let mut import = fixture.imported_resources();
            if !workspace_volume {
                import.resources.volume_name = None;
                import.resources.volume_ownership = None;
            }
            if !codex_volume {
                import.resources.codex_session_volume_name = None;
                import.resources.codex_session_volume_ownership = None;
            }
            import.profile = profile(&target(), &import.resources);
            import.realization = realization(&target(), &import.resources);
            fixture.fake.lock().unwrap().environments.insert(
                import.resources.environment_id.clone(),
                *import.resources.clone(),
            );
            fixture.finish(import.clone()).unwrap();
            fixture.reopen();

            let mut replacement = *import.resources.clone();
            replacement.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
            replacement.container_ownership.receipt_digest = Digest::of_text("replacement-receipt");
            let release = |service: &mut DockerRuntimeControllerService,
                           resources: &DockerResourceSet,
                           generation| {
                service.release_environment(
                    &import.profile.runtime_id,
                    &resources.owner_id,
                    &resources.environment_id,
                    generation,
                    resources,
                )
            };
            assert!(release(&mut fixture.service, &replacement, 1).is_err());
            assert!(release(&mut fixture.service, &replacement, 3).is_err());
            for crossing in ["owner", "nonce", "provider", "workspace", "volume"] {
                let mut foreign = replacement.clone();
                match crossing {
                    "owner" => foreign.container_ownership.owner_id = Id::new("foreign").unwrap(),
                    "nonce" => {
                        foreign.container_ownership.creation_nonce = Id::new("foreign").unwrap();
                    }
                    "provider" => {
                        foreign.container_ownership.provider_id = Id::new("foreign").unwrap();
                    }
                    "workspace" => foreign.workspace_id = Id::new("foreign").unwrap(),
                    "volume" => {
                        if let Some(proof) = foreign.volume_ownership.as_mut() {
                            proof.receipt_digest = Digest::of_text("foreign-volume");
                        } else if let Some(proof) = foreign.codex_session_volume_ownership.as_mut()
                        {
                            proof.receipt_digest = Digest::of_text("foreign-volume");
                        } else {
                            foreign.volume_ownership = Some(foreign.container_ownership.clone());
                        }
                    }
                    _ => unreachable!(),
                }
                assert!(
                    release(&mut fixture.service, &foreign, 2).is_err(),
                    "{crossing}"
                );
            }
            assert!(release(&mut fixture.service, &replacement, 2).unwrap());
            fixture.reopen();
            assert!(!release(&mut fixture.service, &replacement, 2).unwrap());
            assert!(
                fixture
                    .service
                    .capability_snapshot()
                    .unwrap()
                    .environments
                    .is_empty()
            );
            assert!(
                fixture
                    .fake
                    .lock()
                    .unwrap()
                    .environments
                    .contains_key(&replacement.environment_id)
            );
        }
    }

    #[test]
    fn fresh_crossed_imports_fail_before_backend_writes() {
        let mut fixture = FreshFixture::new();
        let original = fixture.imported_resources();
        let before = fs::read(fixture.root.join("docker/docker-runtime-state.json")).ok();
        for crossing in [
            "instance",
            "target",
            "ownership",
            "realization",
            "readiness",
        ] {
            let mut import = original.clone();
            match crossing {
                "instance" => {
                    import.resources.environment_instance_id =
                        spacesuit_core::environment::EnvironmentInstanceId::new("other-instance")
                            .unwrap()
                }
                "target" => import.resources.target_fingerprint = Digest::of_text("other-target"),
                "ownership" => {
                    import.resources.container_ownership.owner_id =
                        Id::new("foreign-project").unwrap()
                }
                "realization" => {
                    import.realization.plan_fingerprint = Digest::of_text("other-plan")
                }
                "readiness" => import.readiness.ssh_host_public_key = Some("invalid".to_owned()),
                _ => unreachable!(),
            }
            assert!(fixture.finish(import).is_err(), "{crossing}");
            assert!(fixture.service.backend.state.environments.is_empty());
            assert_eq!(
                fs::read(fixture.root.join("docker/docker-runtime-state.json")).ok(),
                before
            );
            assert!(fixture.fake.lock().unwrap().calls.is_empty());
        }
        let receipt = fixture.finish(original).unwrap();
        assert_eq!(
            receipt.outcome,
            spacesuit_core::runtime_control::FreshOutcome::Created
        );
    }

    #[test]
    fn fresh_no_effect_wire_excludes_uncertainty() {
        for code in [
            "RTC_AUTH",
            "RTC_REGISTRATION",
            "RTC_FORBIDDEN",
            "RTC_QUOTA",
            "RTC_OWNERSHIP",
            "RTC_CONFLICT",
            "RTC_RUNTIME",
        ] {
            assert!(
                serde_json::from_value::<DockerFreshHostResult>(
                    serde_json::json!({"kind":"no-effect", "errorCode":code})
                )
                .is_ok()
            );
        }
        assert!(
            serde_json::from_value::<DockerFreshHostResult>(
                serde_json::json!({"kind":"no-effect", "errorCode":"RTC_UNCERTAIN"})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<DockerFreshHostResult>(
                serde_json::json!({"kind":"uncertain"})
            )
            .is_ok()
        );
    }

    #[test]
    fn fresh_host_acknowledgements_require_exact_camel_case_identity_fields() {
        for kind in ["fresh-host-registered", "fresh-host-revoked"] {
            let value = serde_json::json!({"kind":kind, "runtimeId":"runtime-1", "hostId":"host-1", "hostGeneration":2});
            let response: DockerControllerAdminResponse =
                serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(response).unwrap(), value);
            for field in ["runtimeId", "hostId", "hostGeneration"] {
                let mut incomplete = value.clone();
                incomplete.as_object_mut().unwrap().remove(field);
                assert!(
                    serde_json::from_value::<DockerControllerAdminResponse>(incomplete).is_err()
                );
            }
        }
    }

    #[test]
    fn fresh_created_repetition_still_validates_provider_import_identity() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let created = fixture.finish(import.clone()).unwrap();
        let calls = fixture.fake.lock().unwrap().calls.clone();
        let before = fs::read(fixture.root.join("docker/docker-runtime-state.json")).unwrap();
        let mut crossed = import.clone();
        crossed.resources.target_fingerprint = Digest::of_text("other-target");
        assert!(fixture.finish(crossed).is_err());
        let mut crossed = import.clone();
        crossed.realization.plan_fingerprint = Digest::of_text("other-realization");
        assert!(fixture.finish(crossed).is_err());
        let mut crossed = import.clone();
        crossed.readiness.ssh_host_public_key = Some("invalid".to_owned());
        assert!(fixture.finish(crossed).is_err());
        assert_eq!(fixture.finish(import).unwrap(), created);
        assert_eq!(fixture.fake.lock().unwrap().calls, calls);
        assert_eq!(
            fs::read(fixture.root.join("docker/docker-runtime-state.json")).unwrap(),
            before
        );
    }

    #[test]
    fn native_absence_inspection_waits_for_owner_and_binds_completion_to_request() {
        let mut fixture = FreshFixture::new();
        let fence = fixture.claim.fence();
        let request = || DockerControllerAdminRequest::CompleteFreshLaunch {
            fence: fence.clone(),
            result: DockerFreshHostResult::NoEffect {
                error_code: RuntimeControllerErrorCode::Runtime,
            },
        };
        let state_path = fixture.root.join("controller/controller-state.json");
        let before = fs::read(&state_path).unwrap();
        let check = fixture
            .service
            .prepare_native_absence(&request())
            .unwrap()
            .unwrap();
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fixture.fake),
        };
        assert_eq!(check.inspect(&mut provider), Ok(true));
        assert_eq!(fs::read(&state_path).unwrap(), before);
        fixture.fake.lock().unwrap().calls.clear();
        for crossed in [
            DockerAbsenceCheck {
                request_digest: Digest::of_text("other-request"),
                ..check.clone()
            },
            DockerAbsenceCheck {
                target_fingerprint: Digest::of_text("other-engine"),
                ..check.clone()
            },
            DockerAbsenceCheck {
                environment_id: Id::new("other-environment").unwrap(),
                ..check.clone()
            },
        ] {
            assert!(
                fixture
                    .service
                    .complete_native_absence(request(), Some((crossed, Ok(true))))
                    .is_err()
            );
            assert_eq!(fs::read(&state_path).unwrap(), before);
        }
        let mut wrong_engine = check.clone();
        wrong_engine.target_fingerprint = Digest::of_text("other-engine");
        assert!(
            DockerFoundationProvider::new_for_mounted_engine(target())
                .inspect_native_absence(&wrong_engine)
                .is_err()
        );
        assert!(
            fixture
                .service
                .complete_native_absence(request(), None)
                .is_err()
        );
        assert_eq!(fs::read(&state_path).unwrap(), before);
        let completed = fixture
            .service
            .complete_native_absence(request(), Some((check, Ok(true))))
            .unwrap();
        assert!(
            matches!(&completed, DockerControllerAdminResponse::FreshCompleted { receipt }
            if receipt.outcome == spacesuit_core::runtime_control::FreshOutcome::Failed)
        );
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        fixture.reopen();
        assert!(
            fixture
                .service
                .prepare_native_absence(&request())
                .unwrap()
                .is_none()
        );
        assert_eq!(
            serde_json::to_value(
                fixture
                    .service
                    .complete_native_absence(request(), None)
                    .unwrap()
            )
            .unwrap(),
            serde_json::to_value(completed).unwrap()
        );
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
    }

    #[test]
    fn fresh_no_effect_needs_independent_absence_and_keeps_partial_or_error_reserved() {
        use spacesuit_core::runtime_control::FreshOutcome;
        for resource in ["container", "volume", "network", "provider-error", "absent"] {
            let mut fixture = FreshFixture::new();
            {
                let mut fake = fixture.fake.lock().unwrap();
                if resource == "provider-error" {
                    fake.fresh_absence_error = true;
                } else if resource != "absent" {
                    fake.fresh_partial_resources.insert(resource);
                }
            }
            let request = DockerControllerAdminRequest::CompleteFreshLaunch {
                fence: fixture.claim.fence(),
                result: DockerFreshHostResult::NoEffect {
                    error_code: RuntimeControllerErrorCode::Runtime,
                },
            };
            let check = fixture
                .service
                .prepare_native_absence(&request)
                .unwrap()
                .unwrap();
            let observation = check.inspect(&mut FakeDockerLifecycle {
                state: Arc::clone(&fixture.fake),
            });
            let DockerControllerAdminResponse::FreshCompleted { receipt } = fixture
                .service
                .complete_native_absence(request, Some((check, observation)))
                .unwrap()
            else {
                panic!("expected Fresh completion")
            };
            assert_eq!(
                receipt.outcome,
                if resource == "absent" {
                    FreshOutcome::Failed
                } else {
                    FreshOutcome::Uncertain
                },
                "{resource}"
            );
            let fake = fixture.fake.lock().unwrap();
            assert_eq!(fake.calls, vec!["fresh-absence"]);
            assert_eq!(
                fake.fresh_absence_requests,
                vec![(
                    fixture.claim.project_id.clone(),
                    fixture.claim.environment_id.clone()
                )]
            );
            let state: serde_json::Value = serde_json::from_slice(
                &fs::read(fixture.root.join("controller/controller-state.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(state.get("freshPending").is_some(), resource != "absent");
        }
    }

    #[test]
    fn delete_compute_observation_requires_fresh_owned_absence_and_preserves_old_contracts() {
        use spacesuit_core::runtime_control::RuntimeControllerOutcome;
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let profile = import.profile.clone();
        fixture.finish(import).unwrap();
        let mut request = observation_request(&profile, &fixture.claim.environment_id).unwrap();
        {
            let mut fake = fixture.fake.lock().unwrap();
            fake.calls.clear();
            fake.fail_next_inspect = true;
        }
        // Failed inspection cannot turn a still-running owned realization into
        // an inactive proof, even when the cached Controller state is intact.
        assert_eq!(
            fixture.service.handle(request.clone()).unwrap().outcome,
            RuntimeControllerOutcome::Failed
        );
        fixture
            .fake
            .lock()
            .unwrap()
            .environments
            .remove(&request.environment_id);
        let observed = fixture.service.handle(request.clone()).unwrap();
        assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(observed.running, Some(false));
        assert_eq!(observed.project_id, None);
        assert_eq!(observed.retained_workspace, None);
        assert_eq!(observed.retained_codex_home, None);
        assert!(observed.validate_for_request(&request).is_ok());
        for version in ["1.0.0", "2.0.0"] {
            request.contract_version = version.to_owned();
            assert_eq!(
                fixture.service.handle(request.clone()).unwrap().outcome,
                RuntimeControllerOutcome::Failed
            );
        }
        request.contract_version = RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned();
        fixture.fake.lock().unwrap().fresh_absence_error = true;
        assert_eq!(
            fixture.service.handle(request).unwrap().outcome,
            RuntimeControllerOutcome::Failed
        );
        let fake = fixture.fake.lock().unwrap();
        assert!(
            fake.calls
                .iter()
                .all(|call| matches!(*call, "inspect" | "cleanup-observe"))
        );
    }

    #[test]
    fn delete_requires_independent_resource_absence_before_deregistration_and_completion() {
        use spacesuit_core::runtime_control::RuntimeControllerOutcome;
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let profile = import.profile.clone();
        fixture.finish(import).unwrap();
        fixture.service.end_fresh_wait();
        let _wait = fixture
            .service
            .begin_host_wait(&fixture.claim.runtime_id, &fixture.claim.host_id, 1)
            .unwrap();
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::DeleteEnvironment,
            runtime_id: profile.runtime_id.clone(),
            project_id: Some(profile.project_id.clone()),
            environment_id: fixture.claim.environment_id.clone(),
            profile_generation: Some(profile.generation),
            expected_environment_generation: Some(1),
            idempotency_key: Id::new("delete-fresh").unwrap(),
            retain_state: Some(false),
        };
        assert_eq!(
            fixture.service.handle(request.clone()).unwrap().outcome,
            RuntimeControllerOutcome::Pending
        );
        let claim = fixture
            .service
            .claim_delete(&fixture.claim.runtime_id, &fixture.claim.host_id, 1)
            .unwrap()
            .unwrap();
        let fences = unregistration_fences(profile.profile_id.as_str(), profile.generation, 1);
        assert!(
            fixture
                .service
                .unregister_environment(
                    &profile.runtime_id,
                    &profile.project_id,
                    &request.environment_id,
                    &fences
                )
                .is_err()
        );
        assert!(
            fixture
                .service
                .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                .is_err()
        );
        {
            let mut fake = fixture.fake.lock().unwrap();
            fake.environments.remove(&request.environment_id);
            fake.fresh_partial_resources.insert("volume");
        }
        assert!(
            fixture
                .service
                .unregister_environment(
                    &profile.runtime_id,
                    &profile.project_id,
                    &request.environment_id,
                    &fences
                )
                .is_err()
        );
        fixture.fake.lock().unwrap().fresh_partial_resources.clear();
        let unregister = DockerControllerAdminRequest::UnregisterEnvironment {
            runtime_id: profile.runtime_id.clone(),
            project_id: profile.project_id.clone(),
            environment_id: request.environment_id.clone(),
            fences,
        };
        let check = fixture
            .service
            .prepare_native_absence(&unregister)
            .unwrap()
            .unwrap();
        let observation = check.inspect(&mut FakeDockerLifecycle {
            state: Arc::clone(&fixture.fake),
        });
        assert!(
            !fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        fixture.fake.lock().unwrap().calls.clear();
        assert!(matches!(
            fixture
                .service
                .complete_native_absence(unregister, Some((check, observation)))
                .unwrap(),
            DockerControllerAdminResponse::Unregistered { removed: true, .. }
        ));
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        fixture.fake.lock().unwrap().fresh_absence_error = true;
        assert!(
            fixture
                .service
                .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                .is_err()
        );
        fixture.fake.lock().unwrap().fresh_absence_error = false;
        let deleted = fixture
            .service
            .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
            .unwrap();
        assert_eq!(deleted.outcome, RuntimeControllerOutcome::Deleted);
        assert_eq!(
            fixture
                .service
                .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                .unwrap(),
            deleted
        );
        assert_eq!(fixture.service.handle(request).unwrap(), deleted);
        assert!(
            fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(
            !fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .any(|call| ["stop", "start"].contains(call))
        );
    }

    #[test]
    fn exact_same_generation_import_preserves_a_stored_v1_profile() {
        let fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        // Use a separate ordinary controller with the same fake provider and resources.
        let ordinary = fixture.root.join("ordinary");
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                ordinary.join("controller"),
                Id::new("runtime-1").unwrap(),
                import.profile.project_quota,
            )
            .unwrap(),
            backend: DockerRuntimeBackend::open_with_provider(
                ordinary.join("docker"),
                target(),
                Box::new(FakeDockerLifecycle {
                    state: Arc::clone(&fixture.fake),
                }),
            )
            .unwrap(),
        };
        let mut legacy = import.profile.clone();
        legacy.contract_version = "1.0.0".to_owned();
        service
            .import_environment(
                legacy.clone(),
                import.realization.clone(),
                1,
                import.readiness.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        let before =
            serde_json::to_vec(service.controller.profile(&legacy.profile_id).unwrap()).unwrap();
        service
            .import_environment(
                import.profile,
                import.realization,
                1,
                import.readiness,
                *import.resources,
            )
            .unwrap();
        assert_eq!(
            serde_json::to_vec(service.controller.profile(&legacy.profile_id).unwrap()).unwrap(),
            before
        );
    }

    fn fake_app_server(request: &AppServerRequest, running: bool) -> AppServerProcess {
        AppServerProcess {
            app_server_instance_id: request.instance_id.clone(),
            process_generation: request.process_generation,
            primary_container_id: request.resources.container_ownership.resource_id.clone(),
            socket_path: format!(
                "/run/spacesuit/app-server/fake-{}.sock",
                request.process_generation
            ),
            pid: running.then_some(42),
            running,
            runtime_digest: request.runtime_digest.clone(),
        }
    }

    fn fake_resources(target: &DockerTarget, running: bool) -> DockerResourceSet {
        fake_resources_for(target, "env-project-1", "imported-environment-1", running)
    }

    fn fake_resources_for(
        target: &DockerTarget,
        environment: &str,
        nonce: &str,
        running: bool,
    ) -> DockerResourceSet {
        let environment_id = Id::new(environment).unwrap();
        let creation_nonce = Id::new(nonce).unwrap();
        let provider_id = Id::new("docker-provider-1").unwrap();
        let project_id = Id::new("project-1").unwrap();
        let proof = |kind: &str| OwnershipProof {
            owner_id: project_id.clone(),
            resource_id: Id::new(format!("{kind}-{environment_id}")).unwrap(),
            provider_id: provider_id.clone(),
            creation_nonce: creation_nonce.clone(),
            receipt_digest: Digest::of_text(&format!("{kind}-{environment_id}-{creation_nonce}")),
        };
        DockerResourceSet {
            target_fingerprint: target.fingerprint().clone(),
            owner_id: project_id.clone(),
            environment_id: environment_id.clone(),
            environment_instance_id: spacesuit_core::environment::EnvironmentInstanceId::default(),
            workspace_id: environment_id.clone(),
            creation_nonce: creation_nonce.clone(),
            image: ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            runtime_user: Id::new("spacesuit").unwrap(),
            engine_authority: DockerEngineAuthorityRequest::strict(),
            network_access: DockerNetworkAccess::Unrestricted,
            private_control_ingress: Some(
                spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh().unwrap(),
            ),
            runtime_security: DockerRuntimeSecurityIntent::restrictive(),
            runtime_resources: Some(ResourceLimits {
                cpu_milli: 1_000,
                memory_bytes: 1_073_741_824,
                process_limit: 512,
                storage_bytes: 10_737_418_240,
            }),
            gpus: Vec::new(),
            projection_mounts: Vec::new(),
            projection_environment: Vec::new(),
            pending_storage_predecessor: None,
            volume_name: Some(format!("workspace-{environment_id}")),
            codex_session_volume_name: Some(format!("codex-{environment_id}")),
            container_name: format!("environment-{environment_id}"),
            compute_instance_id: Some(
                Id::new(format!("compute-instance-{creation_nonce}")).unwrap(),
            ),
            volume_ownership: Some(proof("workspace")),
            codex_session_volume_ownership: Some(proof("codex")),
            container_ownership: proof("environment"),
            network_name: Some(format!("network-{environment_id}")),
            network_ownership: Some(proof("network")),
            private_engine: None,
            running,
        }
    }

    fn request(
        operation: RuntimeControllerOperation,
        idempotency_key: &str,
        expected_generation: Option<u64>,
    ) -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation,
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Some(Id::new("project-1").unwrap()),
            environment_id: Id::new("env-project-1").unwrap(),
            profile_generation: Some(1),
            expected_environment_generation: expected_generation,
            idempotency_key: Id::new(idempotency_key).unwrap(),
            retain_state: matches!(operation, RuntimeControllerOperation::StopEnvironment)
                .then_some(true),
        }
    }

    fn public_key(seed: u8) -> String {
        let mut blob = Vec::with_capacity(51);
        blob.extend_from_slice(&11_u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32_u32.to_be_bytes());
        blob.extend_from_slice(&[seed; 32]);
        format!("ssh-ed25519 {}", general_purpose::STANDARD.encode(blob))
    }

    fn readiness(
        resources: &DockerResourceSet,
        process_generation: u64,
    ) -> DockerEnvironmentReadinessRegistration {
        readiness_for(resources, process_generation, 1, 22022)
    }

    fn readiness_for(
        resources: &DockerResourceSet,
        process_generation: u64,
        key_seed: u8,
        port: u16,
    ) -> DockerEnvironmentReadinessRegistration {
        DockerEnvironmentReadinessRegistration {
            app_server_instance_id: Id::new(format!("app-server-{}", resources.environment_id))
                .unwrap(),
            app_server_process_generation: process_generation,
            app_server_runtime_digest: Digest::of_text("codex-runtime-1"),
            ssh_endpoint: Some(DockerDesktopSshEndpoint {
                host_address: "127.0.0.1".to_owned(),
                host_port: port,
                runtime_user: resources.runtime_user.clone(),
            }),
            ssh_host_public_key: Some(public_key(key_seed)),
            desktop_authorized_public_key: Some(public_key(key_seed.saturating_add(1))),
            radio_authorized_public_key: Some(public_key(key_seed.saturating_add(2))),
        }
    }

    fn open_recovery_service(
        root: &Path,
        fake: &Arc<Mutex<FakeDockerState>>,
    ) -> DockerRuntimeControllerService {
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend: DockerRuntimeBackend::open_with_provider(
                root.join("docker"),
                target(),
                Box::new(FakeDockerLifecycle {
                    state: Arc::clone(fake),
                }),
            )
            .unwrap(),
        };
        service.prune_completed_runtime_deletions().unwrap();
        service
    }

    fn recovery_fixture(
        radio: bool,
    ) -> (
        PathBuf,
        DockerRuntimeControllerService,
        Arc<Mutex<FakeDockerState>>,
    ) {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-service-recovery-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        let mut resources = fake_resources(&target(), false);
        let mut readiness = readiness(&resources, 3);
        if !radio {
            resources.private_control_ingress = None;
            readiness.radio_authorized_public_key = None;
        }
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            ..FakeDockerState::default()
        }));
        let mut service = open_recovery_service(&root, &fake);
        service
            .import_environment(
                profile(&target(), &resources),
                realization(&target(), &resources),
                1,
                readiness,
                resources,
            )
            .unwrap();
        fake.lock().unwrap().calls.clear();
        (root, service, fake)
    }

    #[test]
    fn explicit_observation_commits_only_owner_accepted_facts_and_preserves_absence() {
        let (root, mut service, fake) = recovery_fixture(false);
        let environment_id = Id::new("env-project-1").unwrap();
        let profile = service
            .controller
            .profile(
                &service
                    .controller
                    .environment(&environment_id)
                    .unwrap()
                    .profile_id,
            )
            .unwrap()
            .clone();
        let request = observation_request(&profile, &environment_id).unwrap();
        let job = service.prepare_environment_observation(&request).unwrap();
        assert!(fake.lock().unwrap().calls.is_empty());
        let before = service.capability_snapshot().unwrap();
        fake.lock()
            .unwrap()
            .environments
            .get_mut(&environment_id)
            .unwrap()
            .running = true;
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fake),
        };
        let observed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .observe_environment(&request, job.environment.clone())
        .unwrap();
        assert_eq!(service.capability_snapshot().unwrap(), before);
        let receipt = service
            .complete_environment_observation(&job, Ok(observed))
            .unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(receipt.running, Some(true));
        assert!(
            service.pending_retained_execution().unwrap().is_none(),
            "explicit observation must not repair services"
        );
        assert_eq!(fake.lock().unwrap().calls, ["inspect", "inspect-app"]);
        let job = service.prepare_environment_observation(&request).unwrap();
        fake.lock().unwrap().environments.clear();
        fake.lock().unwrap().fresh_absence_error = true;
        let failed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .observe_environment(&request, job.environment.clone());
        assert!(failed.is_err());
        let receipt = service
            .complete_environment_observation(&job, failed)
            .unwrap();
        assert_eq!(
            receipt.error_code,
            Some(RuntimeControllerErrorCode::Runtime)
        );
        fake.lock().unwrap().fresh_absence_error = false;
        let absent = RetainedDockerEffects {
            provider: &mut provider,
        }
        .observe_environment(&request, job.environment.clone())
        .unwrap();
        assert!(absent.is_none());
        let receipt = service
            .complete_environment_observation(&job, Ok(absent))
            .unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(receipt.running, Some(false));
        assert_eq!(
            service.controller.environment(&environment_id),
            Some(&job.core.environment),
            "absence must preserve exact cleanup ownership"
        );
        let mut crossed = request;
        crossed.runtime_id = Id::new("another-runtime").unwrap();
        assert_eq!(
            service
                .prepare_environment_observation(&crossed)
                .err()
                .unwrap()
                .code,
            RuntimeControllerErrorCode::Auth
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn explicit_observation_rejects_a_result_superseded_by_a_retained_mutation() {
        let (root, mut service, fake) = recovery_fixture(false);
        let job = service.next_service_inspection(&mut None).unwrap().unwrap();
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fake),
        };
        let observed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .observe_environment(&job.core.request, job.environment.clone())
        .unwrap();
        service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-after-inspection",
                Some(1),
            ))
            .unwrap();
        let current = service.capability_snapshot().unwrap();
        assert!(
            service
                .complete_environment_observation(&job, Ok(observed))
                .is_err()
        );
        assert_eq!(service.capability_snapshot().unwrap(), current);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn observation_and_recovery_refresh_process_counters_without_restarting() {
        let (root, mut service, fake) = recovery_fixture(true);
        service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-before-observation",
                Some(1),
            ))
            .unwrap();
        let environment_id = Id::new("env-project-1").unwrap();
        let retained = service.backend.state.environments[&environment_id].clone();
        let original_resources = fake.lock().unwrap().environments.clone();
        for generation in [5, 3] {
            let process = fake_app_server(
                &retained
                    .readiness
                    .app_server_request(retained.resources.clone(), generation)
                    .unwrap(),
                true,
            );
            fake.lock()
                .unwrap()
                .app_servers
                .insert(environment_id.clone(), process.clone());
            fake.lock().unwrap().calls.clear();
            let observed = if generation == 5 {
                service
                    .handle(
                        super::observation_request(
                            &profile(&target(), &retained.resources),
                            &environment_id,
                        )
                        .unwrap(),
                    )
                    .unwrap()
            } else {
                service
                    .recover_next_environment(&mut None)
                    .unwrap()
                    .unwrap()
            };
            assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
            assert_eq!(observed.environment_generation, Some(2));
            assert_eq!(observed.app_server_process_generation, Some(generation));
            assert_eq!(fake.lock().unwrap().environments, original_resources);
            assert_eq!(fake.lock().unwrap().app_servers[&environment_id], process);
            assert!(
                fake.lock()
                    .unwrap()
                    .calls
                    .iter()
                    .all(|call| { matches!(*call, "inspect" | "inspect-app") })
            );
            drop(service);
            service = open_recovery_service(&root, &fake);
            assert_eq!(
                service.capability_snapshot().unwrap().environments[0]
                    .app_server_process_generation,
                generation
            );
        }
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_inspection_admits_repair_without_provider_mutation_and_preserves_compute() {
        let (root, mut service, fake) = recovery_fixture(false);
        fake.lock()
            .unwrap()
            .environments
            .values_mut()
            .next()
            .unwrap()
            .running = true;
        let retained = fake.lock().unwrap().environments.clone();
        let job = service.next_service_inspection(&mut None).unwrap().unwrap();
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fake),
        };
        let observed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .inspect_services(&job)
        .unwrap();
        assert!(service.pending_retained_execution().unwrap().is_none());
        assert!(
            service
                .complete_service_inspection(&job, observed)
                .unwrap()
                .is_none()
        );
        let repair = service.pending_retained_execution().unwrap().unwrap();
        assert!(is_service_recovery(&repair.core.request));
        assert!(
            fake.lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| matches!(*call, "inspect" | "inspect-app"))
        );
        let result = RetainedDockerEffects {
            provider: &mut provider,
        }
        .execute(&repair, |checkpoint| {
            service
                .commit_retained_checkpoint(&repair, checkpoint)
                .map_err(|_| uncertain_failure())
        });
        assert_eq!(
            service
                .complete_retained_execution(&repair, result)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Restarted
        );
        assert_eq!(fake.lock().unwrap().environments, retained);
        assert!(
            !fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .any(|call| matches!(*call, "stop" | "start"))
        );
        let job = service.next_service_inspection(&mut None).unwrap().unwrap();
        let observed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .inspect_services(&job)
        .unwrap();
        assert!(
            service
                .complete_service_inspection(&job, observed)
                .unwrap()
                .is_none()
        );
        assert!(service.pending_retained_execution().unwrap().is_none());
        assert_eq!(
            fake.lock()
                .unwrap()
                .calls
                .iter()
                .filter(|call| **call == "start-app")
                .count(),
            1
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_inspection_cannot_overwrite_a_user_stop_or_repair_stopped_compute() {
        let (root, mut service, fake) = recovery_fixture(false);
        let job = service.next_service_inspection(&mut None).unwrap().unwrap();
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fake),
        };
        let stopped = RetainedDockerEffects {
            provider: &mut provider,
        }
        .inspect_services(&job)
        .unwrap();
        assert!(
            service
                .complete_service_inspection(&job, stopped)
                .unwrap()
                .is_none()
        );
        assert!(service.pending_retained_execution().unwrap().is_none());
        fake.lock()
            .unwrap()
            .environments
            .values_mut()
            .next()
            .unwrap()
            .running = true;
        service.handle(job.core.request.clone()).unwrap();
        let job = service.next_service_inspection(&mut None).unwrap().unwrap();
        let observed = RetainedDockerEffects {
            provider: &mut provider,
        }
        .inspect_services(&job)
        .unwrap();
        assert!(
            service
                .admit_retained_execution(request(
                    RuntimeControllerOperation::StopEnvironment,
                    "user-stop",
                    Some(1)
                ))
                .unwrap()
                .is_none()
        );
        assert!(service.complete_service_inspection(&job, observed).is_err());
        let stop = service.pending_retained_execution().unwrap().unwrap();
        let result = RetainedDockerEffects {
            provider: &mut provider,
        }
        .execute(&stop, |checkpoint| {
            service
                .commit_retained_checkpoint(&stop, checkpoint)
                .map_err(|_| uncertain_failure())
        });
        assert_eq!(
            service
                .complete_retained_execution(&stop, result)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::StoppedRetained
        );
        assert!(!fake.lock().unwrap().calls.contains(&"start-app"));
        assert!(!service.capability_snapshot().unwrap().environments[0].running);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_recovery_preserves_compute_and_reuses_healthy_radio_and_remote_only_clients() {
        for radio in [true, false] {
            let (root, mut service, fake) = recovery_fixture(radio);
            let mut cursor = None;
            assert!(
                service
                    .recover_next_environment(&mut cursor)
                    .unwrap()
                    .is_none()
            );
            let retained = {
                let mut state = fake.lock().unwrap();
                let resources = state.environments.values_mut().next().unwrap();
                resources.running = true; // Docker restored the retained primary.
                resources.clone()
            };
            let receipt = service
                .recover_next_environment(&mut cursor)
                .unwrap()
                .unwrap();
            assert_eq!(receipt.outcome, RuntimeControllerOutcome::Restarted);
            assert_eq!(receipt.environment_generation, Some(2));
            assert_eq!(receipt.app_server_process_generation, Some(4));
            assert!(
                service
                    .recover_next_environment(&mut cursor)
                    .unwrap()
                    .is_none()
            );
            let capability = service.capability_snapshot().unwrap();
            drop(service);
            let mut service = open_recovery_service(&root, &fake);
            assert_eq!(service.capability_snapshot().unwrap(), capability);
            assert!(
                service
                    .recover_next_environment(&mut cursor)
                    .unwrap()
                    .is_none()
            );
            let state = fake.lock().unwrap();
            assert_eq!(
                state.environments.get(&retained.environment_id),
                Some(&retained)
            );
            assert!(
                !state
                    .calls
                    .iter()
                    .any(|call| matches!(*call, "start" | "stop"))
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "start-app")
                    .count(),
                1
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "restore-ssh")
                    .count(),
                1
            );
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_reopens_uncertain_readiness_once_and_respects_a_concurrent_stop() {
        for stopped in [false, true] {
            let (root, mut service, fake) = recovery_fixture(false);
            {
                let mut state = fake.lock().unwrap();
                state.environments.values_mut().next().unwrap().running = true;
                state.ssh_failures_remaining = 2;
            }
            let receipt = service
                .recover_next_environment(&mut None)
                .unwrap()
                .unwrap();
            assert_eq!(
                receipt.error_code,
                Some(RuntimeControllerErrorCode::Uncertain)
            );
            let pending = service.backend.state.pending.as_ref().unwrap();
            assert!(pending.recovery_only);
            let key = pending.request.idempotency_key.clone();
            drop(service);
            if stopped {
                let mut state = fake.lock().unwrap();
                state.environments.values_mut().next().unwrap().running = false;
                state.app_servers.clear();
            }
            let mut service = open_recovery_service(&root, &fake);
            let receipt = service
                .recover_next_environment(&mut None)
                .unwrap()
                .unwrap();
            assert_eq!(receipt.idempotency_key, key);
            assert_eq!(
                receipt.outcome,
                if stopped {
                    RuntimeControllerOutcome::Failed
                } else {
                    RuntimeControllerOutcome::Restarted
                }
            );
            assert!(service.backend.state.pending.is_none());
            assert!(
                service
                    .recover_next_environment(&mut None)
                    .unwrap()
                    .is_none()
            );
            let state = fake.lock().unwrap();
            assert!(
                !state
                    .calls
                    .iter()
                    .any(|call| matches!(*call, "start" | "stop"))
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "start-app")
                    .count(),
                1
            );
            assert_eq!(
                state.environments.values().next().unwrap().running,
                !stopped
            );
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_rejects_missing_foreign_and_restricted_compute_before_effects() {
        for case in ["missing", "foreign", "restricted"] {
            let (root, mut service, fake) = recovery_fixture(false);
            {
                let mut state = fake.lock().unwrap();
                match case {
                    "missing" => state.environments.clear(),
                    "foreign" => {
                        state.environments.values_mut().next().unwrap().owner_id =
                            Id::new("other-project").unwrap()
                    }
                    "restricted" => {
                        state
                            .environments
                            .values_mut()
                            .next()
                            .unwrap()
                            .network_access = DockerNetworkAccess::Isolated
                    }
                    _ => unreachable!(),
                }
            }
            assert!(service.recover_next_environment(&mut None).is_err());
            assert!(service.backend.state.pending.is_none());
            assert!(
                fake.lock()
                    .unwrap()
                    .calls
                    .iter()
                    .all(|call| *call == "inspect")
            );
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_identity_is_private_and_survives_a_crash_before_backend_intent() {
        struct CrashingBackend;
        impl RuntimeBackend for CrashingBackend {
            fn registered_resource_set_fingerprint(
                &self,
                _: &RegisteredEnvironmentProfile,
                _: &RuntimeEnvironmentRecord,
            ) -> Result<Digest, RuntimeBackendFailure> {
                unreachable!()
            }
            fn observe(
                &mut self,
                _: &RegisteredEnvironmentProfile,
                _: &Id,
                _: Option<&RuntimeEnvironmentRecord>,
            ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
                unreachable!()
            }
            fn stop_retained(
                &mut self,
                _: &RegisteredEnvironmentProfile,
                _: &RuntimeEnvironmentRecord,
                _: &RuntimeControllerRequest,
            ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
                unreachable!()
            }
            fn restart(
                &mut self,
                _: &RegisteredEnvironmentProfile,
                _: &RuntimeEnvironmentRecord,
                _: &RuntimeControllerRequest,
            ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
                panic!("injected loss before backend intent")
            }
        }
        let (root, mut service, fake) = recovery_fixture(false);
        fake.lock()
            .unwrap()
            .environments
            .values_mut()
            .next()
            .unwrap()
            .running = true;
        let observe = observation_request(
            &profile(&target(), &fake_resources(&target(), false)),
            &Id::new("env-project-1").unwrap(),
        )
        .unwrap();
        assert_eq!(
            service.handle(observe.clone()).unwrap().outcome,
            RuntimeControllerOutcome::Observed
        );
        fake.lock().unwrap().calls.clear();
        let recovery = request(
            RuntimeControllerOperation::RestartEnvironment,
            "service-recovery-crash",
            Some(1),
        );
        assert!(service.handle(recovery.clone()).is_err());
        assert!(
            service
                .handle_remote(
                    RuntimeControllerRemoteRequest::Retained(recovery.clone()),
                    100
                )
                .is_err()
        );
        assert!(fake.lock().unwrap().calls.is_empty());
        let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            service.controller.handle(recovery, &mut CrashingBackend)
        }));
        assert!(interrupted.is_err());
        assert!(service.backend.state.pending.is_none());
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        let observed = service.handle(observe).unwrap();
        assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(observed.environment_generation, Some(2));
        assert_eq!(observed.app_server_process_generation, Some(4));
        assert!(
            !fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .any(|call| matches!(*call, "start" | "stop"))
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remote_only_readiness_preserves_exact_key_and_network_boundaries() {
        let mut resources = fake_resources(&target(), false);
        let original = readiness(&resources, 3);
        let legacy = serde_json::to_value(&original).unwrap();
        assert!(legacy["radioAuthorizedPublicKey"].is_string());
        assert_eq!(
            serde_json::from_value::<DockerEnvironmentReadinessRegistration>(legacy).unwrap(),
            original
        );
        let mut runtime_only = original.clone();
        runtime_only.desktop_authorized_public_key = None;
        runtime_only.validate_for_resources(&resources).unwrap();
        let encoded = serde_json::to_value(&runtime_only).unwrap();
        assert!(encoded.get("desktopAuthorizedPublicKey").is_none());
        assert_eq!(
            serde_json::from_value::<DockerEnvironmentReadinessRegistration>(encoded).unwrap(),
            runtime_only
        );
        let mut remote_only = original.clone();
        remote_only.radio_authorized_public_key = None;
        assert!(remote_only.validate_for_resources(&resources).is_err());
        resources.private_control_ingress = None;
        remote_only.validate_for_resources(&resources).unwrap();
        let encoded = serde_json::to_value(&remote_only).unwrap();
        assert!(encoded.get("radioAuthorizedPublicKey").is_none());
        assert_eq!(
            serde_json::from_value::<DockerEnvironmentReadinessRegistration>(encoded).unwrap(),
            remote_only
        );
        for key in [
            original.desktop_authorized_public_key.unwrap(),
            original.ssh_host_public_key.unwrap(),
            "invalid".to_owned(),
        ] {
            remote_only.radio_authorized_public_key = Some(key);
            assert!(remote_only.validate().is_err());
        }
    }

    #[test]
    fn local_unregistration_resumes_after_backend_commit_and_preserves_other_environments() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-unregister-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let first = fake_resources(&target, false);
        let second = fake_resources_for(&target, "env-project-2", "imported-environment-2", false);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([
                (first.environment_id.clone(), first.clone()),
                (second.environment_id.clone(), second.clone()),
            ]),
            ..FakeDockerState::default()
        }));
        let reopen = || DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend: DockerRuntimeBackend::open_with_provider(
                root.join("docker"),
                target.clone(),
                Box::new(FakeDockerLifecycle {
                    state: Arc::clone(&fake),
                }),
            )
            .unwrap(),
        };
        let mut service = reopen();
        let mut first_realization = realization(&target, &first);
        first_realization.profile_generation = 2;
        let mut first_profile = profile(&target, &first);
        first_profile.generation = 2;
        first_profile.realization_digest = first_realization.digest().unwrap();
        let first_fences = unregistration_fences("profile-1", 2, 2);
        service
            .import_environment(
                first_profile,
                first_realization,
                2,
                readiness(&first, 1),
                first.clone(),
            )
            .unwrap();

        let mut second_realization = realization(&target, &second);
        second_realization.profile_id = Id::new("profile-2").unwrap();
        second_realization.plan_fingerprint = Digest::of_text("resolved-project-plan-2");
        let mut second_profile = profile(&target, &second);
        second_profile.profile_id = second_realization.profile_id.clone();
        second_profile.realization_digest = second_realization.digest().unwrap();
        service
            .import_environment(
                second_profile,
                second_realization,
                1,
                readiness_for(&second, 1, 7, 22023),
                second.clone(),
            )
            .unwrap();

        // TC-CON-HOST-CONTROL-002: retained receipts belong to the same exact
        // registration and must survive the cut until its retry completes.
        for (resources, generation) in [(&first, 2), (&second, 1)] {
            let mut stop = request(
                RuntimeControllerOperation::StopEnvironment,
                resources.environment_id.as_str(),
                Some(generation),
            );
            stop.environment_id = resources.environment_id.clone();
            stop.profile_generation = Some(generation);
            assert_eq!(
                service.handle(stop).unwrap().outcome,
                RuntimeControllerOutcome::StoppedRetained
            );
        }
        let read_controller = || {
            serde_json::from_slice::<serde_json::Value>(
                &fs::read(root.join("controller/controller-state.json")).unwrap(),
            )
            .unwrap()
        };
        let before = read_controller();
        let compute_calls = fake.lock().unwrap().calls.clone();
        assert_eq!(before["receipts"].as_object().unwrap().len(), 2);
        assert!(
            before["receipts"]
                .get(first.environment_id.as_str())
                .is_some()
        );

        // Simulate losing the process after the real backend store commit but
        // before the Controller store retirement. Do not synthesize state files.
        assert!(
            service
                .backend
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &first.owner_id,
                    &first.environment_id,
                    &Id::new("profile-1").unwrap(),
                    2,
                    2,
                )
                .unwrap()
        );
        drop(service);
        let mut service = reopen();
        assert!(
            !service
                .backend
                .state
                .environments
                .contains_key(&first.environment_id)
        );
        assert!(
            service
                .controller
                .environment(&first.environment_id)
                .is_some()
        );
        assert_eq!(read_controller(), before);

        let state_paths = [
            root.join("docker/docker-runtime-state.json"),
            root.join("controller/controller-state.json"),
            root.join("controller/controller-journal.jsonl"),
        ];
        let snapshots = state_paths.each_ref().map(|path| fs::read(path).unwrap());
        for (runtime, project, fences) in [
            (
                "runtime-1",
                "project-1",
                unregistration_fences("profile-1", 1, 2),
            ),
            (
                "runtime-1",
                "project-1",
                unregistration_fences("profile-1", 2, 1),
            ),
            (
                "runtime-1",
                "project-1",
                unregistration_fences("profile-2", 2, 2),
            ),
            ("foreign-runtime", "project-1", first_fences.clone()),
            ("runtime-1", "foreign-project", first_fences.clone()),
        ] {
            assert!(
                service
                    .unregister_environment(
                        &Id::new(runtime).unwrap(),
                        &Id::new(project).unwrap(),
                        &first.environment_id,
                        &fences,
                    )
                    .is_err()
            );
            assert_eq!(
                state_paths.each_ref().map(|path| fs::read(path).unwrap()),
                snapshots
            );
        }

        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &first.environment_id,
                    &first_fences,
                )
                .unwrap()
        );
        assert_eq!(service.capability_snapshot().unwrap().environments.len(), 1);
        assert_eq!(
            service.capability_snapshot().unwrap().environments[0].environment_id,
            second.environment_id
        );
        assert_eq!(service.backend.state.environments.len(), 1);
        assert_eq!(service.backend.state.realizations.len(), 1);

        drop(service);
        let mut service = reopen();
        let after = read_controller();
        assert!(
            service
                .controller
                .environment(&first.environment_id)
                .is_none()
        );
        assert!(
            service
                .controller
                .profile(&Id::new("profile-1").unwrap())
                .is_none()
        );
        assert!(
            after["receipts"]
                .get(first.environment_id.as_str())
                .is_none()
        );
        for field in ["environments", "receipts"] {
            assert_eq!(
                after[field][second.environment_id.as_str()],
                before[field][second.environment_id.as_str()]
            );
        }
        assert_eq!(
            after["profiles"]["profile-2"],
            before["profiles"]["profile-2"]
        );
        assert_eq!(fs::read(&state_paths[0]).unwrap(), snapshots[0]);
        let finalized = state_paths.each_ref().map(|path| fs::read(path).unwrap());

        assert!(
            !service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &first.environment_id,
                    &first_fences,
                )
                .unwrap()
        );
        assert_eq!(
            state_paths.each_ref().map(|path| fs::read(path).unwrap()),
            finalized
        );
        assert_eq!(fake.lock().unwrap().calls, compute_calls);
        assert_eq!(fake.lock().unwrap().environments.len(), 2);
        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &second.environment_id,
                    &unregistration_fences("profile-2", 1, 2),
                )
                .is_err()
        );
        assert_eq!(service.capability_snapshot().unwrap().environments.len(), 1);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unregistration_recovers_a_backend_first_replacement_import() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-replacement-cleanup-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let resources = fake_resources(&target, false);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            ..FakeDockerState::default()
        }));
        let backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        service
            .import_environment(
                profile(&target, &resources),
                realization(&target, &resources),
                1,
                readiness(&resources, 1),
                resources.clone(),
            )
            .unwrap();

        let mut next_realization = realization(&target, &resources);
        next_realization.profile_generation = 2;
        next_realization.plan_fingerprint = Digest::of_text("resolved-project-plan-2");
        let mut next_profile = profile(&target, &resources);
        next_profile.generation = 2;
        next_profile.realization_digest = next_realization.digest().unwrap();
        service
            .backend
            .import_environment(
                &next_profile,
                next_realization,
                1,
                readiness(&resources, 1),
                resources.clone(),
            )
            .unwrap();

        assert_eq!(
            service
                .controller
                .environment(&resources.environment_id)
                .unwrap()
                .profile_generation,
            1
        );
        assert_eq!(
            service
                .backend
                .environment_unregistration_fence(&resources.environment_id)
                .unwrap()
                .unwrap()
                .profile_generation,
            2
        );
        let fences = DockerControllerUnregistrationFences {
            previous: Some(DockerControllerEnvironmentFence {
                profile_id: Id::new("profile-1").unwrap(),
                profile_generation: 1,
                environment_generation: 1,
            }),
            current: DockerControllerEnvironmentFence {
                profile_id: Id::new("profile-1").unwrap(),
                profile_generation: 2,
                environment_generation: 1,
            },
        };
        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        assert!(
            service
                .controller
                .environment(&resources.environment_id)
                .is_none()
        );
        assert!(service.backend.state.environments.is_empty());
        assert!(
            !service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unregistration_recovers_a_backend_first_initial_import() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-initial-cleanup-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let resources = fake_resources(&target, false);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            ..FakeDockerState::default()
        }));
        let backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle { state: fake }),
        )
        .unwrap();
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        let initial_profile = profile(&target, &resources);
        service
            .backend
            .import_environment(
                &initial_profile,
                realization(&target, &resources),
                1,
                readiness(&resources, 1),
                resources.clone(),
            )
            .unwrap();

        assert!(
            service
                .controller
                .environment(&resources.environment_id)
                .is_none()
        );
        let fences = unregistration_fences("profile-1", 1, 1);
        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        assert!(service.backend.state.environments.is_empty());
        assert!(
            !service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn controller_admin_unregistration_has_a_closed_typed_wire_contract() {
        let request = DockerControllerAdminRequest::UnregisterEnvironment {
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            environment_id: Id::new("environment-1").unwrap(),
            fences: unregistration_fences("profile-1", 3, 4),
        };
        let encoded = serde_json::to_value(&request).unwrap();
        assert_eq!(encoded["kind"], "unregister-environment");
        assert_eq!(encoded["fences"]["current"]["profileId"], "profile-1");
        assert_eq!(encoded["fences"]["current"]["profileGeneration"], 3);
        assert_eq!(encoded["fences"]["current"]["environmentGeneration"], 4);
        assert!(serde_json::from_value::<DockerControllerAdminRequest>(encoded.clone()).is_ok());
        let mut missing_profile_fence = encoded.clone();
        missing_profile_fence["fences"]["current"]
            .as_object_mut()
            .unwrap()
            .remove("profileGeneration");
        assert!(
            serde_json::from_value::<DockerControllerAdminRequest>(missing_profile_fence).is_err()
        );
        let mut crossed = encoded;
        crossed["unknownField"] = serde_json::json!(true);
        assert!(serde_json::from_value::<DockerControllerAdminRequest>(crossed).is_err());

        let response = DockerControllerAdminResponse::Unregistered {
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            environment_id: Id::new("environment-1").unwrap(),
            fences: unregistration_fences("profile-1", 3, 4),
            removed: true,
        };
        let encoded = serde_json::to_value(response).unwrap();
        assert_eq!(encoded["fences"]["current"]["profileId"], "profile-1");
        assert_eq!(encoded["fences"]["current"]["profileGeneration"], 3);
        assert!(serde_json::from_value::<DockerControllerAdminResponse>(encoded).is_ok());
    }

    #[test]
    fn local_import_preserves_compute_ownership_through_readiness_successors() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-successor-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let first_resources = fake_resources(&target, false);
        let first_readiness = readiness(&first_resources, 1);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(
                first_resources.environment_id.clone(),
                first_resources.clone(),
            )]),
            ..FakeDockerState::default()
        }));
        let backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        service
            .import_environment(
                profile(&target, &first_resources),
                realization(&target, &first_resources),
                1,
                first_readiness.clone(),
                first_resources.clone(),
            )
            .unwrap();

        let mut replacement = first_resources.clone();
        replacement.container_name = "replacement-environment".to_owned();
        replacement.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
        replacement.container_ownership.resource_id = Id::new("replacement-environment").unwrap();
        replacement.container_ownership.receipt_digest =
            Digest::of_text("replacement-environment-receipt");
        let mut successor_readiness = first_readiness;
        successor_readiness.app_server_process_generation = 2;
        successor_readiness.app_server_runtime_digest = Digest::of_text("codex-runtime-2");
        successor_readiness.ssh_endpoint.as_mut().unwrap().host_port = 22023;
        successor_readiness.radio_authorized_public_key = Some(public_key(9));

        let successor_contract = |resources: &DockerResourceSet, generation| {
            let mut realization = realization(&target, resources);
            realization.profile_generation = generation;
            realization.plan_fingerprint =
                Digest::of_text(&format!("resolved-project-plan-{generation}"));
            let mut profile = profile(&target, resources);
            profile.generation = generation;
            profile.realization_digest = realization.digest().unwrap();
            (profile, realization)
        };

        let mut drifted = replacement.clone();
        drifted.volume_ownership.as_mut().unwrap().receipt_digest =
            Digest::of_text("crossed-workspace");
        fake.lock()
            .unwrap()
            .environments
            .insert(drifted.environment_id.clone(), drifted.clone());
        let (drifted_profile, drifted_realization) = successor_contract(&drifted, 2);
        assert!(
            service
                .import_environment(
                    drifted_profile,
                    drifted_realization,
                    2,
                    successor_readiness.clone(),
                    drifted,
                )
                .is_err()
        );
        assert_eq!(
            service.capability_snapshot().unwrap().environments[0].environment_generation,
            1
        );

        fake.lock()
            .unwrap()
            .environments
            .insert(replacement.environment_id.clone(), replacement.clone());
        let (successor_profile, successor_realization) = successor_contract(&replacement, 2);
        service
            .import_environment(
                successor_profile,
                successor_realization,
                2,
                successor_readiness.clone(),
                replacement.clone(),
            )
            .unwrap();
        let capability = service.capability_snapshot().unwrap();
        assert_eq!(capability.environments[0].profile_generation, 2);
        assert_eq!(capability.environments[0].environment_generation, 2);
        assert_eq!(capability.environments[0].app_server_process_generation, 2);
        assert_eq!(service.backend.state.realizations.len(), 1);

        let mut refreshed_readiness = successor_readiness;
        refreshed_readiness.radio_authorized_public_key = Some(public_key(10));
        let (refreshed_profile, refreshed_realization) = successor_contract(&replacement, 3);

        let mut crossed_readiness = refreshed_readiness.clone();
        crossed_readiness.app_server_instance_id = Id::new("crossed-app-server").unwrap();
        assert!(
            service
                .import_environment(
                    refreshed_profile.clone(),
                    refreshed_realization.clone(),
                    2,
                    crossed_readiness,
                    replacement.clone(),
                )
                .is_err()
        );

        let mut drifted_resources = replacement.clone();
        drifted_resources
            .runtime_resources
            .as_mut()
            .unwrap()
            .cpu_milli = 2_000;
        fake.lock().unwrap().environments.insert(
            drifted_resources.environment_id.clone(),
            drifted_resources.clone(),
        );
        let (drifted_profile, drifted_realization) = successor_contract(&drifted_resources, 3);
        assert!(
            service
                .import_environment(
                    drifted_profile,
                    drifted_realization,
                    2,
                    refreshed_readiness.clone(),
                    drifted_resources,
                )
                .is_err()
        );

        fake.lock()
            .unwrap()
            .environments
            .insert(replacement.environment_id.clone(), replacement.clone());
        service
            .import_environment(
                refreshed_profile,
                refreshed_realization,
                2,
                refreshed_readiness.clone(),
                replacement,
            )
            .unwrap();
        let capability = service.capability_snapshot().unwrap();
        assert_eq!(capability.environments[0].profile_generation, 3);
        assert_eq!(capability.environments[0].environment_generation, 2);
        assert_eq!(capability.environments[0].app_server_process_generation, 2);
        assert_eq!(
            service
                .backend
                .state
                .environments
                .get(&Id::new("env-project-1").unwrap())
                .unwrap()
                .readiness
                .radio_authorized_public_key,
            refreshed_readiness.radio_authorized_public_key
        );
        assert_eq!(service.backend.state.realizations.len(), 1);

        let runtime_id = Id::new("runtime-1").unwrap();
        let project_id = Id::new("project-1").unwrap();
        let environment_id = Id::new("env-project-1").unwrap();
        let profile_id = Id::new("profile-1").unwrap();
        assert!(
            service
                .controller
                .validate_imported_environment_unregistration(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    &profile_id,
                    2,
                    2,
                )
                .is_err()
        );
        assert!(
            service
                .backend
                .validate_environment_unregistration(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    &profile_id,
                    2,
                    2,
                )
                .is_err()
        );
        assert!(
            service
                .unregister_environment(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    &DockerControllerUnregistrationFences {
                        previous: None,
                        current: DockerControllerEnvironmentFence {
                            profile_id: profile_id.clone(),
                            profile_generation: 2,
                            environment_generation: 2,
                        },
                    },
                )
                .is_err()
        );
        assert_eq!(
            service.capability_snapshot().unwrap().environments[0].profile_generation,
            3
        );
        assert_eq!(service.backend.state.environments.len(), 1);
        assert_eq!(service.backend.state.realizations.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retained_restart_is_idempotent_and_fails_closed_on_missing_or_drifted_compute() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-journey-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let imported_resources = fake_resources(&target, false);
        let realization = realization(&target, &imported_resources);
        let readiness = readiness(&imported_resources, 3);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(
                imported_resources.environment_id.clone(),
                imported_resources.clone(),
            )]),
            ..FakeDockerState::default()
        }));
        let backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        service
            .import_environment(
                profile(&target, &imported_resources),
                realization,
                1,
                readiness,
                imported_resources,
            )
            .unwrap();
        assert_eq!(service.backend.state.realizations.len(), 1);
        assert_eq!(service.backend.state.environments.len(), 1);
        let capability = service.capability_snapshot().unwrap();
        assert_eq!(capability.runtime_id, Id::new("runtime-1").unwrap());
        assert_eq!(capability.environments.len(), 1);
        assert_eq!(
            capability.environments[0].environment_id,
            Id::new("env-project-1").unwrap()
        );
        assert_eq!(capability.environments[0].profile_generation, 1);
        assert_eq!(capability.environments[0].environment_generation, 1);
        assert_eq!(capability.environments[0].app_server_process_generation, 3);
        assert!(!capability.environments[0].running);

        let restart = request(
            RuntimeControllerOperation::RestartEnvironment,
            "restart-1",
            Some(1),
        );
        let restarted = service.handle(restart.clone()).unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_generation, Some(2));
        assert_eq!(restarted.app_server_process_generation, Some(4));
        assert_eq!(service.handle(restart).unwrap(), restarted);

        let stopped = service
            .handle(request(
                RuntimeControllerOperation::StopEnvironment,
                "stop-1",
                Some(2),
            ))
            .unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(stopped.environment_generation, Some(2));

        fake.lock().unwrap().fail_next_inspect = true;
        let missing = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-missing-1",
                Some(2),
            ))
            .unwrap();
        assert_eq!(missing.outcome, RuntimeControllerOutcome::Failed);

        let mut foreign = fake
            .lock()
            .unwrap()
            .environments
            .get(&Id::new("env-project-1").unwrap())
            .cloned()
            .unwrap();
        foreign.container_ownership.resource_id = Id::new("foreign-primary").unwrap();
        fake.lock()
            .unwrap()
            .environments
            .insert(Id::new("env-project-1").unwrap(), foreign);
        let drifted = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-drifted-1",
                Some(2),
            ))
            .unwrap();
        assert_eq!(drifted.outcome, RuntimeControllerOutcome::Failed);
        fs::remove_dir_all(root).unwrap();
    }

    // I03/I07: the same retained restart can execute without a writable store.
    #[test]
    fn retained_executor_resumes_owner_checkpoints_and_metadata_only_completion() {
        // Initial intent, stopped compute, started compute and final backend
        // completion each survive a lost acknowledgement. The core receipt is
        // deliberately absent until the reopened owner accepts the result.
        for boundary in 0..4 {
            let (root, mut service, fake) = recovery_fixture(true);
            let request = request(
                RuntimeControllerOperation::RestartEnvironment,
                "worker-restart",
                Some(1),
            );
            assert!(
                service
                    .admit_retained_execution(request.clone())
                    .unwrap()
                    .is_none()
            );
            let job = service.pending_retained_execution().unwrap().unwrap();
            assert!(fake.lock().unwrap().calls.is_empty());
            let mut provider = FakeDockerLifecycle {
                state: Arc::clone(&fake),
            };
            let mut index = 0;
            let result = RetainedDockerEffects {
                provider: &mut provider,
            }
            .execute(&job, |checkpoint| {
                service
                    .commit_retained_checkpoint(&job, checkpoint)
                    .unwrap();
                let fail = index == boundary;
                index += 1;
                if fail {
                    Err(uncertain_failure())
                } else {
                    Ok(())
                }
            });
            assert!(result.as_ref().unwrap_err().may_have_mutated);
            assert_eq!(
                service
                    .complete_retained_execution(&job, result)
                    .unwrap()
                    .outcome,
                RuntimeControllerOutcome::Uncertain
            );
            let calls_before = fake.lock().unwrap().calls.clone();
            drop(service);
            let mut service = open_recovery_service(&root, &fake);
            let resumed = service.pending_retained_execution().unwrap().unwrap();
            let result = RetainedDockerEffects {
                provider: &mut provider,
            }
            .execute(&resumed, |checkpoint| {
                service
                    .commit_retained_checkpoint(&resumed, checkpoint)
                    .map_err(|_| uncertain_failure())
            });
            let receipt = service
                .complete_retained_execution(&resumed, result)
                .unwrap();
            assert_eq!(receipt.outcome, RuntimeControllerOutcome::Restarted);
            assert_eq!(receipt.environment_generation, Some(2));
            assert_eq!(receipt.app_server_process_generation, Some(4));
            assert_eq!(
                service.admit_retained_execution(request).unwrap(),
                Some(receipt)
            );
            assert!(service.pending_retained_execution().unwrap().is_none());
            let calls = fake.lock().unwrap().calls.clone();
            if boundary == 3 {
                assert_eq!(
                    calls, calls_before,
                    "backend completion needs no repeated Docker work"
                );
            }
            for effect in ["start", "start-app", "restore-ssh"] {
                assert_eq!(
                    calls.iter().filter(|call| **call == effect).count(),
                    1,
                    "repeated {effect} after boundary {boundary}"
                );
            }
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn retained_executor_stop_preserves_files_and_rejects_foreign_completion() {
        let (root, mut service, fake) = recovery_fixture(false);
        let request = request(
            RuntimeControllerOperation::StopEnvironment,
            "worker-stop",
            Some(1),
        );
        let prior = service
            .backend
            .state
            .environments
            .values()
            .next()
            .unwrap()
            .clone();
        assert!(
            service
                .admit_retained_execution(request.clone())
                .unwrap()
                .is_none()
        );
        let job = service.pending_retained_execution().unwrap().unwrap();
        let mut crossed = prior.clone();
        crossed.resources.container_ownership.creation_nonce = Id::new("foreign-nonce").unwrap();
        assert!(
            service
                .commit_retained_checkpoint(
                    &job,
                    DockerRetainedCheckpoint(RetainedCheckpoint::Complete(Box::new(crossed)))
                )
                .is_err()
        );
        assert_eq!(
            serde_json::to_value(service.backend.state.environments.values().next().unwrap())
                .unwrap(),
            serde_json::to_value(&prior).unwrap()
        );
        let mut provider = FakeDockerLifecycle {
            state: Arc::clone(&fake),
        };
        let result = RetainedDockerEffects {
            provider: &mut provider,
        }
        .execute(&job, |checkpoint| {
            service
                .commit_retained_checkpoint(&job, checkpoint)
                .map_err(|_| uncertain_failure())
        });
        let receipt = service.complete_retained_execution(&job, result).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::StoppedRetained);
        let after = service.backend.state.environments.values().next().unwrap();
        assert_eq!(
            after.resources.volume_ownership,
            prior.resources.volume_ownership
        );
        assert_eq!(
            after.resources.codex_session_volume_ownership,
            prior.resources.codex_session_volume_ownership
        );
        assert_eq!(
            service.admit_retained_execution(request).unwrap(),
            Some(receipt)
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // I03/I07: the same retained restart can execute without a writable store.
    // A rejected/lost checkpoint acknowledgement stops further effects; the
    // next executor observes what actually happened instead of stopping twice.
    #[test]
    fn retained_restart_checkpoint_acknowledgements_fence_and_resume_effects() {
        for (boundary, saved_before_failure) in
            (0..2).flat_map(|boundary| [false, true].map(|saved| (boundary, saved)))
        {
            let target = target();
            let resources = fake_resources(&target, true);
            let realization = realization(&target, &resources);
            let readiness = readiness(&resources, 1);
            let pending = PendingDockerMutation {
                request: request(
                    RuntimeControllerOperation::RestartEnvironment,
                    "restart-checkpoint",
                    Some(1),
                ),
                realization_digest: realization.digest().unwrap(),
                environment_generation: 2,
                target_app_server_process_generation: 2,
                prior: resources.clone(),
                resources: None,
                recovery_only: false,
            };
            let fake = Arc::new(Mutex::new(FakeDockerState {
                environments: BTreeMap::from([(
                    resources.environment_id.clone(),
                    resources.clone(),
                )]),
                ..FakeDockerState::default()
            }));
            let mut provider = FakeDockerLifecycle {
                state: Arc::clone(&fake),
            };
            let mut durable = pending.clone();
            let mut checkpoints = 0;
            let first = RetainedDockerEffects {
                provider: &mut provider,
            }
            .resume_restart(pending, &realization, &readiness, |next| {
                let failing = checkpoints == boundary;
                checkpoints += 1;
                if !failing || saved_before_failure {
                    durable = next;
                }
                if failing {
                    Err(uncertain_failure())
                } else {
                    Ok(())
                }
            });
            assert!(first.unwrap_err().may_have_mutated);
            {
                let state = fake.lock().unwrap();
                assert_eq!(
                    state.calls.iter().filter(|call| **call == "start").count(),
                    boundary
                );
                assert!(!state.calls.contains(&"start-app"));
                assert!(!state.calls.contains(&"restore-ssh"));
            }
            let mut restarted_provider = FakeDockerLifecycle {
                state: Arc::clone(&fake),
            };
            let (restored, ready) = RetainedDockerEffects {
                provider: &mut restarted_provider,
            }
            .resume_restart(durable, &realization, &readiness, |_| Ok(()))
            .unwrap();
            assert_eq!(restored, resources);
            assert_eq!(ready.app_server_process_generation, 2);
            assert_eq!(ready.ssh_host_public_key, readiness.ssh_host_public_key);
            let state = fake.lock().unwrap();
            for effect in ["stop", "start", "start-app", "restore-ssh"] {
                assert_eq!(
                    state.calls.iter().filter(|call| **call == effect).count(),
                    1,
                    "repeated {effect}"
                );
            }
        }
    }

    #[test]
    fn strong_network_restart_is_rejected_before_provider_mutation() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-strong-restart-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let mut resources = fake_resources(&target, true);
        resources.network_access = DockerNetworkAccess::Isolated;
        let readiness = readiness(&resources, 3);
        let app_server = fake_app_server(
            &readiness.app_server_request(resources.clone(), 3).unwrap(),
            true,
        );
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            app_servers: BTreeMap::from([(resources.environment_id.clone(), app_server)]),
            ..FakeDockerState::default()
        }));
        let backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        let strong_profile = profile(&target, &resources);
        service
            .import_environment(
                strong_profile.clone(),
                realization(&target, &resources),
                1,
                readiness,
                resources,
            )
            .unwrap();
        fake.lock().unwrap().calls.clear();

        let recorded = service
            .controller
            .environment(&Id::new("env-project-1").unwrap())
            .unwrap()
            .clone();
        let failure = service
            .backend
            .restart(
                &strong_profile,
                &recorded,
                &request(
                    RuntimeControllerOperation::RestartEnvironment,
                    "strong-provider-restart-1",
                    Some(1),
                ),
            )
            .unwrap_err();
        assert!(!failure.retryable);
        assert!(!failure.may_have_mutated);
        assert!(service.backend.state.pending.is_none());
        assert!(fake.lock().unwrap().calls.is_empty());

        let receipt = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "strong-controller-restart-1",
                Some(1),
            ))
            .unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert!(
            service
                .recover_next_environment(&mut None)
                .unwrap()
                .is_none()
        );
        let state = fake.lock().unwrap();
        assert!(state.calls.is_empty());
        assert!(
            state
                .environments
                .get(&Id::new("env-project-1").unwrap())
                .unwrap()
                .running
        );
        drop(state);

        let observed = service
            .handle(
                observation_request(&strong_profile, &Id::new("env-project-1").unwrap()).unwrap(),
            )
            .unwrap();
        assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(observed.running, Some(true));
        let stopped = service
            .handle(request(
                RuntimeControllerOperation::StopEnvironment,
                "strong-stop-1",
                Some(1),
            ))
            .unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(stopped.running, Some(false));
        let capability = service.capability_snapshot().unwrap();
        assert!(!capability.environments[0].running);
        assert!(!capability.environments[0].restart_supported);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn same_project_environments_keep_independent_docker_resources_and_lifecycle() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-multiple-environments-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();

        let first_resources =
            fake_resources_for(&target, "env-project-1", "imported-environment-1", false);
        let second_resources =
            fake_resources_for(&target, "env-project-2", "imported-environment-2", false);
        let first_realization = realization(&target, &first_resources);
        let first_profile = profile(&target, &first_resources);
        let mut second_realization = realization(&target, &second_resources);
        second_realization.profile_id = Id::new("profile-2").unwrap();
        let mut second_profile = profile(&target, &second_resources);
        second_profile.profile_id = second_realization.profile_id.clone();
        second_profile.realization_digest = second_realization.digest().unwrap();
        let first_readiness = readiness_for(&first_resources, 3, 1, 22022);
        let second_readiness = readiness_for(&second_resources, 5, 4, 22023);
        assert_ne!(
            first_resources.container_name,
            second_resources.container_name
        );
        assert_ne!(first_resources.volume_name, second_resources.volume_name);
        assert_ne!(
            first_resources.codex_session_volume_name,
            second_resources.codex_session_volume_name
        );
        assert_ne!(first_readiness.ssh_endpoint, second_readiness.ssh_endpoint);

        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([
                (
                    first_resources.environment_id.clone(),
                    first_resources.clone(),
                ),
                (
                    second_resources.environment_id.clone(),
                    second_resources.clone(),
                ),
            ]),
            ..FakeDockerState::default()
        }));
        let backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target,
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = DockerRuntimeControllerService {
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        service
            .import_environment(
                first_profile,
                first_realization,
                1,
                first_readiness,
                first_resources.clone(),
            )
            .unwrap();
        service
            .import_environment(
                second_profile,
                second_realization,
                1,
                second_readiness,
                second_resources.clone(),
            )
            .unwrap();
        let third_resources = fake_resources_for(
            &service.backend.state.target,
            "env-project-3",
            "imported-environment-3",
            false,
        );
        let mut third_realization = realization(&service.backend.state.target, &third_resources);
        third_realization.profile_id = Id::new("profile-3").unwrap();
        let mut third_profile = profile(&service.backend.state.target, &third_resources);
        third_profile.profile_id = third_realization.profile_id.clone();
        third_profile.realization_digest = third_realization.digest().unwrap();
        assert!(
            service
                .import_environment(
                    third_profile,
                    third_realization,
                    1,
                    readiness_for(&third_resources, 7, 7, 22024),
                    third_resources,
                )
                .is_err()
        );
        assert_eq!(service.backend.state.environments.len(), 2);
        assert_eq!(service.backend.state.realizations.len(), 2);

        let mut restart_second = request(
            RuntimeControllerOperation::RestartEnvironment,
            "restart-environment-2",
            Some(1),
        );
        restart_second.environment_id = second_resources.environment_id.clone();
        let restarted = service.handle(restart_second).unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_id, second_resources.environment_id);
        assert_eq!(restarted.environment_generation, Some(2));
        let state = fake.lock().unwrap();
        assert!(
            state
                .environments
                .get(&second_resources.environment_id)
                .unwrap()
                .running
        );
        assert!(
            !state
                .environments
                .get(&first_resources.environment_id)
                .unwrap()
                .running
        );
        drop(state);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn readiness_accepts_only_the_supported_network_topologies() {
        let target = target();
        let default_allow = fake_resources(&target, true);
        let readiness = readiness(&default_allow, 7);
        readiness.validate_for_resources(&default_allow).unwrap();

        let mut strong = default_allow.clone();
        strong.network_access = DockerNetworkAccess::Isolated;
        readiness.validate_for_resources(&strong).unwrap();

        let mut incomplete_strong = strong.clone();
        incomplete_strong.private_control_ingress = None;
        assert!(
            readiness
                .validate_for_resources(&incomplete_strong)
                .is_err()
        );

        let mut incomplete_default_allow = default_allow;
        incomplete_default_allow.network_name = None;
        assert!(
            readiness
                .validate_for_resources(&incomplete_default_allow)
                .is_err()
        );
    }

    #[test]
    fn failed_directory_sync_retains_the_previous_backend_snapshot() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-state-sync-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        let (store, state) = DockerBackendStore::open(&root, target.clone()).unwrap();
        store.save(&state).unwrap();
        let state_path = root.join("docker-runtime-state.json");
        let original = fs::read(&state_path).unwrap();

        assert!(
            store
                .save_with_directory_sync(&state, |_| {
                    Err(HostControlError::backend_failure(false))
                })
                .is_err()
        );
        let backup = state_path.with_extension("json.previous");
        assert!(state_path.is_file());
        assert_eq!(fs::read(&backup).unwrap(), original);

        fs::remove_file(&state_path).unwrap();
        drop(store);
        let (reopened, recovered) = DockerBackendStore::open(&root, target).unwrap();
        assert_eq!(serde_json::to_vec(&recovered).unwrap(), original);
        drop(reopened);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn registration_persists_only_public_exact_readiness() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-registration-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let resources = fake_resources(&target, false);
        let readiness = readiness(&resources, 7);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            ..FakeDockerState::default()
        }));
        let mut backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        backend
            .import_environment(
                &profile(&target, &resources),
                realization(&target, &resources),
                1,
                readiness.clone(),
                resources.clone(),
            )
            .unwrap();
        let persisted = fs::read_to_string(root.join("docker/docker-runtime-state.json")).unwrap();
        assert!(persisted.contains("\"appServerProcessGeneration\":7"));
        assert!(persisted.contains(readiness.ssh_host_public_key.as_ref().unwrap()));
        assert!(persisted.contains(readiness.desktop_authorized_public_key.as_deref().unwrap()));
        assert!(persisted.contains(readiness.radio_authorized_public_key.as_deref().unwrap()));
        assert!(!persisted.contains("\"pid\""));
        assert!(!persisted.contains("socketPath"));
        assert!(!persisted.contains("privateKey"));
        assert!(!persisted.contains("command"));
        fs::remove_dir_all(root).unwrap();
    }
}
