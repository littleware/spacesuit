//! Docker physical effects used by the shared lifecycle owner.
use spacesuit_core::{
    backend::{
        AppServerRequest, CapturedExecRequest, CapturedExecResult, CodexUpdateRequest,
        ContainerImage, DeletionObservation, DeletionOutcome, Provider, ProviderFailure,
        ProviderKind, RuntimeEffect, RuntimeEffectResponse, RuntimePackageActivation,
        RuntimeProvider, RuntimeRecoveryObservation, RuntimeResources, RuntimeSshEndpoint,
        RuntimeTarget,
    },
    configuration::Digest,
    environment::EnvironmentInstanceId,
    host_control::{
        HostControlError, Id, OwnershipProof, require_exact_ownership,
        require_same_ownership_lineage,
    },
    network_control::PrivateControlIngress,
    operations::ResourceObservation,
};

use crate::{
    DockerFoundationProvider, DockerFoundationRequest, DockerFoundationResponse,
    DockerNetworkAccess, DockerResourceSet, DockerTarget,
};

impl RuntimeTarget for DockerTarget {
    fn provider(&self) -> ProviderKind {
        ProviderKind::Docker
    }
    fn fingerprint(&self) -> &Digest {
        self.fingerprint()
    }
}

impl RuntimeResources for DockerResourceSet {
    type Target = DockerTarget;
    type ResponseExtension = crate::DockerProviderResponseExtension;
    type Discovery = crate::DockerEngineObservation;
    type InventoryObservation = ();

    fn inventory_observation(&self) -> Option<Self::InventoryObservation> {
        None
    }

    fn with_observation(&self, _: &Self::ResponseExtension) -> Result<Self, HostControlError> {
        Ok(self.clone())
    }

    fn lineage_matches(
        &self,
        next: &Self,
        cleanup: Option<&spacesuit_core::operations::DestructivePreview>,
    ) -> bool {
        let current = self;
        use spacesuit_core::operations::DurabilityScope;
        let replaced =
            |scope| cleanup.is_some_and(|preview| preview.selected_scopes.contains(&scope));
        let engine_matches = match (&current.private_engine, &next.private_engine) {
            (Some(current), Some(next)) => {
                let mut current = current.clone();
                current.running = next.running;
                current == *next || replaced(DurabilityScope::Engine) && current.plan == next.plan
            }
            (None, None) => true,
            _ => false,
        };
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
            && engine_matches
            && require_same_ownership_lineage(
                &current.container_ownership,
                &next.container_ownership,
            )
            .is_ok()
            && (replaced(DurabilityScope::Workspace)
                || current.volume_ownership == next.volume_ownership)
            && (replaced(DurabilityScope::CodexSession)
                || current.codex_session_volume_ownership == next.codex_session_volume_ownership)
            && match (&current.network_ownership, &next.network_ownership) {
                (Some(current), Some(next)) if replaced(DurabilityScope::Compute) => {
                    current.resource_id == next.resource_id
                        && require_same_ownership_lineage(current, next).is_ok()
                }
                (Some(current), Some(next)) => require_exact_ownership(current, next).is_ok(),
                (None, None) => true,
                _ => false,
            }
    }

    fn target_fingerprint(&self) -> &Digest {
        &self.target_fingerprint
    }
    fn project_id(&self) -> &Id {
        &self.owner_id
    }
    fn environment_id(&self) -> &Id {
        &self.environment_id
    }
    fn environment_instance_id(&self) -> &EnvironmentInstanceId {
        &self.environment_instance_id
    }
    fn creation_nonce(&self) -> &Id {
        &self.creation_nonce
    }
    fn image(&self) -> &ContainerImage {
        &self.image
    }
    fn runtime_user(&self) -> &Id {
        &self.runtime_user
    }
    fn primary_ownership(&self) -> &OwnershipProof {
        &self.container_ownership
    }
    fn compute_instance_id(&self) -> Option<&Id> {
        self.compute_instance_id.as_ref()
    }
    fn running(&self) -> bool {
        self.running
    }
    fn compute_stopped(&self) -> bool {
        !self.running
            && self
                .private_engine
                .as_ref()
                .is_none_or(|engine| !engine.running)
    }
    fn record_stopped(&mut self) {
        self.running = false;
        if let Some(engine) = self.private_engine.as_mut() {
            engine.running = false;
        }
    }
    fn requires_native_lifecycle(&self) -> bool {
        self.defers_runtime_activation()
    }
    fn has_pending_storage_transfer(&self) -> bool {
        self.pending_storage_predecessor.is_some()
    }
    fn radio_ssh_endpoint(
        &self,
    ) -> Result<spacesuit_core::backend::RuntimeRadioSshEndpoint, HostControlError> {
        let publication =
            spacesuit_core::network_control::RequestedPublication::codex_desktop_ssh()
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
        Ok(spacesuit_core::backend::RuntimeRadioSshEndpoint {
            host: self.container_name.clone(),
            port: publication.environment_port,
            runtime_user: self.runtime_user.clone(),
        })
    }
    fn with_private_control_ingress(&self, ingress: Option<PrivateControlIngress>) -> Self {
        let mut resources = self.clone();
        resources.private_control_ingress = ingress;
        resources
    }
    fn defers_runtime_activation(&self) -> bool {
        self.network_access == DockerNetworkAccess::Isolated
    }
    fn private_control_ingress(&self) -> Option<&PrivateControlIngress> {
        self.private_control_ingress.as_ref()
    }
    fn accepts_ssh_endpoint(&self, endpoint: &RuntimeSshEndpoint) -> bool {
        endpoint.runtime_user == self.runtime_user
            && endpoint
                .host_address
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
            && endpoint.host_port > 0
            && self.network_name.is_some()
            && self.network_ownership.is_some()
    }
    fn identity_fingerprint(&self) -> Result<Digest, HostControlError> {
        let mut value = serde_json::to_value(self)
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let object = value
            .as_object_mut()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        object.remove("running");
        object.remove("computeInstanceId");
        object.remove("pendingStoragePredecessor");
        if let Some(engine) = object
            .get_mut("privateEngine")
            .and_then(serde_json::Value::as_object_mut)
        {
            engine.remove("running");
        }
        Digest::of_json(&value).map_err(|_| HostControlError::provider_contract_mismatch())
    }
    fn validate_removal(
        &self,
        preview: &spacesuit_core::operations::DestructivePreview,
    ) -> Result<(), HostControlError> {
        let plan = preview
            .plan_fingerprint
            .as_ref()
            .ok_or_else(HostControlError::destructive_refused)?;
        if &spacesuit_core::backend::removal_preview(
            preview.operation,
            self,
            plan,
            preview.selected_scopes.clone(),
        )? != preview
        {
            return Err(HostControlError::destructive_refused());
        }
        crate::RemoveWorkspaceRequest::new(
            self.clone(),
            preview.destructive_authorization_id.clone(),
            crate::lifecycle::docker_cleanup_scopes(preview)?,
        )?;
        Ok(())
    }
    fn resource_observations(&self) -> Result<Vec<ResourceObservation>, HostControlError> {
        crate::lifecycle::resource_observations(self)
    }
}

impl RuntimeProvider for DockerFoundationProvider {
    fn publish_live_auth_view(
        &mut self,
        resources: &DockerResourceSet,
        mount: &spacesuit_core::projections::ProjectionMount,
    ) -> Result<(), ProviderFailure> {
        self.publish_auth_view(resources, mount)
    }
    type ResourceSet = DockerResourceSet;

    fn collaboration_payload(
        &mut self,
        resources: Option<&DockerResourceSet>,
        bundle: &spacesuit_collaboration_protocol::payload::Bundle,
        configuration: &spacesuit_collaboration_protocol::Configuration,
        generation: u64,
    ) -> Result<spacesuit_collaboration_protocol::payload::Descriptor, ProviderFailure> {
        DockerFoundationProvider::collaboration_payload(
            self,
            resources,
            bundle,
            configuration,
            generation,
        )
    }
    fn collaboration_hub(
        &mut self,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError> {
        DockerFoundationProvider::collaboration_hub(self, action, body)
    }
    fn hub_request(
        &mut self,
        access: spacesuit_core::backend::RuntimeHubAccess,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError> {
        let body = zeroize::Zeroizing::new(if body.is_null() {
            Vec::new()
        } else {
            serde_json::to_vec(&body).map_err(|_| HostControlError::provider_contract_mismatch())?
        });
        let response = match access {
            spacesuit_core::backend::RuntimeHubAccess::Admin => {
                crate::radio_system::hub_admin_for_context(
                    self.execution_context.as_str(),
                    [action],
                    body,
                )
            }
            spacesuit_core::backend::RuntimeHubAccess::Reconcile => {
                crate::radio_system::hub_reconcile_for_context(
                    self.execution_context.as_str(),
                    [action],
                    body,
                )
            }
        }?;
        serde_json::from_slice(&response)
            .map_err(|_| HostControlError::provider_contract_mismatch())
    }
    fn restore_hub_attachment(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<(), ProviderFailure> {
        self.restore_radio_hub_attachment(resources).map(|_| ())
    }
    fn restore_environment_ssh(
        &mut self,
        resources: &DockerResourceSet,
        process: &crate::AppServerProcess,
        desktop_key: Option<&[u8]>,
        radio_key: Option<&[u8]>,
        environment_generation: u64,
        expected: &spacesuit_core::backend::RuntimeSshReady,
    ) -> Result<spacesuit_core::backend::RuntimeSshReady, ProviderFailure> {
        DockerFoundationProvider::restore_environment_ssh(
            self,
            resources,
            process,
            desktop_key,
            radio_key,
            environment_generation,
            &expected.host_public_key,
        )
    }
    fn target(&self) -> DockerTarget {
        DockerFoundationProvider::target(self).clone()
    }
    fn confirm_runtime(
        &mut self,
        resources: &DockerResourceSet,
        expected: &spacesuit_core::codex::CodexRuntimeIdentity,
    ) -> Result<bool, ProviderFailure> {
        self.confirm_codex_runtime(resources, expected)
    }
    fn runtime_is_quiescent(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        self.codex_runtime_is_quiescent(resources)
    }

    fn open_transport(
        &mut self,
        resources: &DockerResourceSet,
        process: &spacesuit_core::codex::AppServerProcess,
        access: spacesuit_core::backend::RuntimeTransportAccess,
    ) -> Result<Box<dyn spacesuit_core::backend::RuntimeConnection>, ProviderFailure> {
        let connection = match access {
            spacesuit_core::backend::RuntimeTransportAccess::New => {
                self.open_app_server_proxy(resources, process)
            }
            spacesuit_core::backend::RuntimeTransportAccess::Retained => {
                self.reopen_app_server_proxy(resources, process)
            }
        }?;
        Ok(Box::new(connection))
    }
    fn validate_transport(
        &mut self,
        resources: &DockerResourceSet,
        process: &spacesuit_core::codex::AppServerProcess,
    ) -> Result<(), ProviderFailure> {
        self.validate_app_server_proxy_target(resources, process)
            .map(|_| ())
    }
    fn retained_transport_matches(
        &self,
        resources: &DockerResourceSet,
        process: &spacesuit_core::codex::AppServerProcess,
    ) -> bool {
        self.admitted_proxy_target_matches(resources, process)
    }
    fn fork(&self) -> Box<dyn RuntimeProvider<ResourceSet = DockerResourceSet>> {
        Box::new(self.fork_for_effects())
    }
    fn set_launch_progress_observer(
        &mut self,
        observer: Option<spacesuit_core::backend::LaunchProgressObserver>,
    ) {
        self.launch_progress_observer = observer;
    }
    fn realize(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: spacesuit_core::backend::RuntimeWorkspaceRequest<DockerResourceSet>,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure> {
        let ensure = self
            .workspace_request(effect, request)
            .map_err(invalid_effect)?;
        self.runtime_effect(
            effect,
            DockerFoundationRequest::EnsureWorkspace(ensure),
            workspace_result,
        )
    }
    fn reconcile_projection_files(
        &mut self,
        resources: &DockerResourceSet,
        previous: &[spacesuit_core::projections::ProjectionFileRecord],
        files: Vec<spacesuit_core::projections::ProjectionFile>,
    ) -> Result<Vec<spacesuit_core::projections::ProjectionFileRecord>, ProviderFailure> {
        DockerFoundationProvider::reconcile_projection_files(self, resources, previous, files)
    }
    fn publish_context_injection(
        &mut self,
        resources: &DockerResourceSet,
        files: Vec<spacesuit_core::projections::ContextInjectionFile>,
    ) -> Result<(), ProviderFailure> {
        DockerFoundationProvider::publish_context_injection(self, resources, files).map(|_| ())
    }
    fn reconcile_codex_managed_requirements(
        &mut self,
        resources: &DockerResourceSet,
        requirements: Option<spacesuit_core::projections::PreparedManagedCodexRequirements>,
    ) -> Result<(), ProviderFailure> {
        DockerFoundationProvider::reconcile_codex_managed_requirements(
            self,
            resources,
            requirements,
        )
    }
    fn authentication_matches(
        &mut self,
        resources: &DockerResourceSet,
        snapshot: &spacesuit_core::projections::AuthenticationSnapshot,
    ) -> Result<bool, ProviderFailure> {
        self.codex_authentication_matches(resources, snapshot)
    }
    fn has_authentication(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<bool, ProviderFailure> {
        self.has_codex_authentication(resources)
    }
    fn publish_authentication(
        &mut self,
        resources: &DockerResourceSet,
        snapshot: spacesuit_core::projections::AuthenticationSnapshot,
    ) -> Result<(), ProviderFailure> {
        self.publish_codex_authentication(resources, snapshot)
            .map(|_| ())
    }
    fn publish_generated(
        &mut self,
        resources: &DockerResourceSet,
        files: Vec<spacesuit_core::projections::ProjectionFile>,
    ) -> Result<(), ProviderFailure> {
        self.publish_projection_files(resources, files).map(|_| ())
    }
    fn discover_app_server(
        &mut self,
        resources: &DockerResourceSet,
        instance: &Id,
        runtime: &Digest,
    ) -> Result<Option<spacesuit_core::codex::AppServerProcess>, ProviderFailure> {
        DockerFoundationProvider::discover_app_server(self, resources, instance, runtime)
    }
    fn retained_services_need_recovery(
        &mut self,
        request: AppServerRequest<DockerResourceSet>,
    ) -> Result<bool, ProviderFailure> {
        self.retained_service_failure_hint(request)
    }
    fn observe_protection(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        self.observe_retained_protection(resources)
    }
    fn observe_recovery(
        &mut self,
        request: AppServerRequest<DockerResourceSet>,
    ) -> Result<RuntimeRecoveryObservation<DockerResourceSet>, ProviderFailure> {
        self.observe_retained_services(request)
    }
    fn observe_running_app_server(
        &mut self,
        resources: &DockerResourceSet,
        instance: &Id,
        runtime: &Digest,
        generation: u64,
    ) -> Result<Option<spacesuit_core::codex::AppServerProcess>, ProviderFailure> {
        DockerFoundationProvider::observe_running_app_server(
            self, resources, instance, runtime, generation,
        )
    }
    fn inspect_app_server_runtime(
        &mut self,
        resources: &DockerResourceSet,
        instance: &Id,
    ) -> Result<
        (
            spacesuit_core::codex::CodexRuntimeIdentity,
            Option<spacesuit_core::codex::AppServerProcess>,
        ),
        ProviderFailure,
    > {
        DockerFoundationProvider::inspect_app_server_runtime(self, resources, instance)
    }
    fn start_environment_ssh(
        &mut self,
        resources: &DockerResourceSet,
        process: &spacesuit_core::codex::AppServerProcess,
        desktop_key: Option<&[u8]>,
        radio_key: Option<(&[u8], u64)>,
    ) -> Result<spacesuit_core::backend::RuntimeSshReady, ProviderFailure> {
        DockerFoundationProvider::start_environment_ssh(
            self,
            resources,
            process,
            desktop_key,
            radio_key,
        )
    }
    fn discover(&mut self) -> Result<crate::DockerEngineObservation, ProviderFailure> {
        self.observe_engine()
    }
    fn complete_storage_transfer(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        DockerFoundationProvider::complete_storage_transfer(self, resources)
    }
    fn observe_cleanup_resources(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<DockerResourceSet, ProviderFailure> {
        DockerFoundationProvider::observe_cleanup_resources(self, resources)
    }
    fn remaining_resources(
        &mut self,
        resources: &DockerResourceSet,
    ) -> Result<Vec<ResourceObservation>, ProviderFailure> {
        DockerFoundationProvider::remaining_resources(self, resources)
    }
    fn preview_creation_resources(
        &mut self,
        project: &Id,
        instance: &EnvironmentInstanceId,
        effects: &[(Id, Id)],
    ) -> Result<Vec<OwnershipProof>, ProviderFailure> {
        DockerFoundationProvider::preview_creation_resources(self, project, instance, effects)
    }
    fn remove_creation_resources(
        &mut self,
        project: &Id,
        instance: &EnvironmentInstanceId,
        effects: &[(Id, Id)],
        _progress: Option<&DockerResourceSet>,
    ) -> Result<(), ProviderFailure> {
        DockerFoundationProvider::remove_creation_resources(self, project, instance, effects)
    }
    fn fresh_resources_absent(
        &mut self,
        project: &Id,
        environment: &Id,
    ) -> Result<bool, ProviderFailure> {
        DockerFoundationProvider::fresh_resources_absent(self, project, environment)
    }
    fn process_lifetime(
        &mut self,
        resources: &DockerResourceSet,
        process: &spacesuit_core::codex::AppServerProcess,
    ) -> Result<spacesuit_core::codex::ProcessLifetime, ProviderFailure> {
        self.codex_process_lifetime(resources, process)
    }
    fn capture_codex_drain(
        &mut self,
        resources: &DockerResourceSet,
        process: &spacesuit_core::codex::AppServerProcess,
    ) -> Result<spacesuit_core::codex::DrainIdentity, ProviderFailure> {
        DockerFoundationProvider::capture_codex_drain(self, resources, process)
    }
    fn drain_codex(
        &mut self,
        resources: &DockerResourceSet,
        drain: &spacesuit_core::codex::DrainIdentity,
    ) -> Result<bool, ProviderFailure> {
        DockerFoundationProvider::drain_codex(self, resources, drain)
    }
    fn prepare_runtime_package(
        &mut self,
        resources: &DockerResourceSet,
        package: &spacesuit_core::codex::PreparedPackage,
        archive: Vec<u8>,
    ) -> Result<(), ProviderFailure> {
        self.prepare_codex_package(resources, package, archive)
    }
    fn activate_prepared_runtime(
        &mut self,
        resources: &DockerResourceSet,
        package: &spacesuit_core::codex::PreparedPackage,
    ) -> Result<spacesuit_core::codex::CodexRuntimeIdentity, ProviderFailure> {
        self.publish_codex_package(resources, package)
    }
    fn inspect(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: DockerResourceSet,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure> {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::Inspect(resources),
            workspace_result,
        )
    }
    fn start_compute(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: DockerResourceSet,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure> {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::Start(resources),
            workspace_result,
        )
    }
    fn stop_compute(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: DockerResourceSet,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure> {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::Stop(resources),
            workspace_result,
        )
    }
    fn inspect_runtime(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: DockerResourceSet,
    ) -> Result<
        RuntimeEffectResponse<DockerResourceSet, spacesuit_core::codex::CodexRuntimeIdentity>,
        ProviderFailure,
    > {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::InspectCodex(resources),
            runtime_result,
        )
    }
    fn inspect_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: AppServerRequest<DockerResourceSet>,
    ) -> Result<
        RuntimeEffectResponse<DockerResourceSet, spacesuit_core::codex::AppServerProcess>,
        ProviderFailure,
    > {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::InspectAppServer(request),
            app_server_result,
        )
    }
    fn start_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: AppServerRequest<DockerResourceSet>,
    ) -> Result<
        RuntimeEffectResponse<DockerResourceSet, spacesuit_core::codex::AppServerProcess>,
        ProviderFailure,
    > {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::StartAppServer(request),
            app_server_result,
        )
    }
    fn stop_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: AppServerRequest<DockerResourceSet>,
    ) -> Result<
        RuntimeEffectResponse<DockerResourceSet, spacesuit_core::codex::AppServerProcess>,
        ProviderFailure,
    > {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::StopAppServer(request),
            app_server_result,
        )
    }
    fn exec(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: CapturedExecRequest<DockerResourceSet>,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, CapturedExecResult>, ProviderFailure> {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::Exec(request),
            |payload| match payload {
                DockerFoundationResponse::Exec(result) => Some(result),
                _ => None,
            },
        )
    }
    fn activate_runtime_package(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: CodexUpdateRequest<DockerResourceSet>,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, RuntimePackageActivation>, ProviderFailure>
    {
        self.runtime_effect(
            effect,
            DockerFoundationRequest::UpdateCodex(Box::new(request)),
            |payload| match payload {
                DockerFoundationResponse::CodexRuntime(runtime) => {
                    Some(RuntimePackageActivation::Active(runtime))
                }
                DockerFoundationResponse::Rejected(rejection)
                    if matches!(
                        rejection.code,
                        crate::FoundationRejectionCode::DkrArtifactIntegrity
                            | crate::FoundationRejectionCode::DkrProcessConflict
                    ) =>
                {
                    Some(RuntimePackageActivation::Refused {
                        reason: rejection.message,
                    })
                }
                _ => None,
            },
        )
    }
    fn remove_resources(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: DockerResourceSet,
        preview: &spacesuit_core::operations::DestructivePreview,
        authorization: Id,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, Vec<DeletionObservation>>, ProviderFailure>
    {
        resources
            .validate_removal(preview)
            .map_err(invalid_effect)?;
        let scopes = crate::lifecycle::docker_cleanup_scopes(preview).map_err(invalid_effect)?;
        let cleanup =
            crate::RemoveWorkspaceRequest::new(resources, authorization.clone(), scopes.clone())
                .map_err(invalid_effect)?;
        let response = self.runtime_effect(
            effect,
            DockerFoundationRequest::Remove(cleanup),
            |payload| match payload {
                DockerFoundationResponse::Cleanup(receipt)
                    if receipt.destructive_authorization_id == authorization
                        && receipt.authorized_scopes == scopes =>
                {
                    Some(receipt)
                }
                _ => None,
            },
        )?;
        let observed_at = response.envelope.observed_at.clone();
        Ok(spacesuit_core::backend::ProviderResponse {
            envelope: response.envelope,
            extension: response.extension,
            payload: response.payload.map(|receipt| {
                receipt
                    .removed_resources
                    .into_iter()
                    .map(|ownership| DeletionObservation {
                        ownership,
                        outcome: DeletionOutcome::Absent,
                        observed_at: observed_at.clone(),
                    })
                    .collect()
            }),
        })
    }
}

impl DockerFoundationProvider {
    fn workspace_request(
        &mut self,
        effect: &RuntimeEffect<'_>,
        mut input: spacesuit_core::backend::RuntimeWorkspaceRequest<DockerResourceSet>,
    ) -> Result<crate::EnsureWorkspaceRequest, HostControlError> {
        use crate::lifecycle::{
            configure_workspace_request, configured_private_engine_plan,
            configured_runtime_security, creation_nonce,
        };
        if !effect.plan.binds_configuration(&input.configuration) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let target = self.target().clone();
        let environment = spacesuit_core::environment::PreparedEnvironment::from_configuration(
            &input.configuration,
            &input.environment_instance,
        )
        .map_err(|error| HostControlError::invalid(error.to_string()))?;
        let owner = Id::new(input.configuration.project_id())?;
        let environment_id = Id::new(environment.environment_id())?;
        let nonce = creation_nonce(
            &owner,
            &environment_id,
            input.workspace.workspace_id(),
            target.fingerprint(),
        )?;
        crate::lifecycle::configure_workspace_credentials(
            self,
            &input.workspace,
            &input.projections.files,
            &mut input.projections.forwarded_secrets,
        )?;
        if !input.projections.forwarded_secrets.is_empty() {
            return Err(HostControlError::invalid(
                "selected secret has no runtime consumer",
            ));
        }
        let request = crate::EnsureWorkspaceRequest::new(
            owner.clone(),
            environment_id.clone(),
            nonce,
            input.image,
            environment.runtime_user(),
            input.workspace,
        )?
        .with_dev_container_attach(input.dev_container_attach)
        .with_projections(input.projections.mounts, input.projections.environment)?;
        let ingress = input
            .configuration
            .radio_enabled()
            .then(spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh)
            .transpose()
            .map_err(|error| HostControlError::invalid(error.to_string()))?;
        let mut request = configure_workspace_request(
            request,
            &input.configuration,
            &environment,
            &target,
            configured_runtime_security(&input.configuration, &target)?,
            configured_private_engine_plan(&input.configuration)?,
            ingress,
        )?;
        if let Some(prior) = input.prior {
            if prior.target_fingerprint != *target.fingerprint()
                || prior.owner_id != owner
                || prior.environment_id != environment_id
                || prior.environment_instance_id != input.environment_instance
            {
                return Err(HostControlError::invalid(
                    "prior workspace belongs to another environment",
                ));
            }
            if input.rebuild {
                request = request
                    .with_prior_replaceable_compute_ownership(prior.container_ownership.clone());
            }
            request = request.with_prior_resources(prior);
        }
        Ok(request)
    }

    fn runtime_effect<T>(
        &mut self,
        effect: &RuntimeEffect<'_>,
        payload: DockerFoundationRequest,
        select: impl FnOnce(DockerFoundationResponse) -> Option<T>,
    ) -> Result<RuntimeEffectResponse<DockerResourceSet, T>, ProviderFailure> {
        let request = payload
            .bind(
                self.target(),
                effect.plan,
                effect.operation_id.clone(),
                effect.idempotency_key.clone(),
            )
            .map_err(invalid_effect)?;
        let response = Provider::invoke(self, request)?;
        let rejected = matches!(response.payload, DockerFoundationResponse::Rejected(_));
        let payload = select(response.payload);
        if payload.is_none() && !rejected {
            return Err(ProviderFailure {
                diagnostic: None,
                retryable: false,
                may_have_mutated: true,
            });
        }
        Ok(spacesuit_core::backend::ProviderResponse {
            envelope: response.envelope,
            extension: response.extension,
            payload,
        })
    }
}

fn invalid_effect(_: HostControlError) -> ProviderFailure {
    ProviderFailure {
        diagnostic: None,
        retryable: false,
        may_have_mutated: false,
    }
}

fn workspace_result(payload: DockerFoundationResponse) -> Option<DockerResourceSet> {
    match payload {
        DockerFoundationResponse::Workspace(resources) => Some(*resources),
        _ => None,
    }
}
fn runtime_result(
    payload: DockerFoundationResponse,
) -> Option<spacesuit_core::codex::CodexRuntimeIdentity> {
    match payload {
        DockerFoundationResponse::CodexRuntime(runtime) => Some(runtime),
        _ => None,
    }
}
fn app_server_result(
    payload: DockerFoundationResponse,
) -> Option<spacesuit_core::codex::AppServerProcess> {
    match payload {
        DockerFoundationResponse::AppServer(process) => Some(process),
        _ => None,
    }
}

impl spacesuit_core::backend::RuntimeConnection for crate::DockerProxyConnection {
    fn take_stdin(&mut self) -> Option<Box<dyn std::io::Write + Send>> {
        crate::DockerProxyConnection::take_stdin(self)
            .map(|stream| Box::new(stream) as Box<dyn std::io::Write + Send>)
    }
    fn take_stdout(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        crate::DockerProxyConnection::take_stdout(self)
            .map(|stream| Box::new(stream) as Box<dyn std::io::Read + Send>)
    }
    fn take_stderr(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        crate::DockerProxyConnection::take_stderr(self)
            .map(|stream| Box::new(stream) as Box<dyn std::io::Read + Send>)
    }
    fn try_wait(&mut self) -> std::io::Result<Option<spacesuit_core::backend::RuntimeExit>> {
        crate::DockerProxyConnection::try_wait(self).map(|status| {
            status.map(|status| spacesuit_core::backend::RuntimeExit {
                exit_code: status.code(),
            })
        })
    }
    fn terminate(&mut self) {
        crate::DockerProxyConnection::terminate(self);
    }
}

impl spacesuit_core::backend::RuntimeDiscovery<DockerResourceSet>
    for crate::DockerEngineObservation
{
    fn target(&self) -> &DockerTarget {
        &self.target
    }
    fn architecture(&self) -> spacesuit_core::operations::TargetArchitecture {
        self.architecture
    }
    fn capabilities(
        &self,
        configuration: &spacesuit_core::configuration::ConfigurationDocument,
        observed_at: &str,
        expires_at: &str,
    ) -> Result<
        spacesuit_core::configuration::BackendCapabilityInput,
        spacesuit_core::configuration::ConfigurationError,
    > {
        crate::lifecycle::engine_backend_observations(configuration, self, observed_at, expires_at)
    }
    fn environment_state(
        &self,
        resources: &DockerResourceSet,
        plan: Digest,
        evidence: spacesuit_core::operations::ContractRecordReference,
        updated_at: String,
    ) -> Result<spacesuit_core::operations::EnvironmentStateRecord, HostControlError> {
        crate::lifecycle::engine_environment_state(self, resources, plan, evidence, updated_at)
    }
}
