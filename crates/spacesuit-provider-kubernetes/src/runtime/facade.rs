//! The shared lifecycle owner drives this physical adapter on both backends.
use super::*;
use spacesuit_core::{
    backend::{
        AppServerRequest, CapturedExecRequest, CapturedExecResult, CodexUpdateRequest,
        DeletionObservation, DeletionOutcome, ProviderError, ProviderErrorCategory,
        ProviderFailure, ProviderResponseEnvelope, ProviderStatus, RuntimeConnection,
        RuntimeEffectResponse, RuntimeHubAccess, RuntimePackageActivation, RuntimeProvider,
        RuntimeSshReady, RuntimeTransportAccess, RuntimeWorkspaceRequest,
    },
    codex::{
        AppServerProcess, CodexRuntimeIdentity, DrainIdentity, OfficialCodexRelease,
        PreparedPackage, ProcessLifetime,
    },
    environment::EnvironmentInstanceId,
    host_control::{HostControlError, OwnershipProof},
    operations::{DestructivePreview, ResourceObservation},
    projections::{
        AuthenticationSnapshot, ContextInjectionFile, PreparedManagedCodexRequirements,
        ProjectionFile, ProjectionFileRecord,
    },
};

type Effect<T> = Result<RuntimeEffectResponse<KubernetesResourceSet, T>, ProviderFailure>;

fn invalid() -> KubernetesError {
    failure(
        KubernetesReason::StateIncompatible,
        "physical runtime request does not match its observation",
    )
}

impl RuntimeProvider for KubernetesRuntimeProvider {
    type ResourceSet = KubernetesResourceSet;

    fn target(&self) -> KubernetesTarget {
        self.target.clone()
    }
    fn fork(&self) -> Box<dyn RuntimeProvider<ResourceSet = KubernetesResourceSet>> {
        Box::new(self.clone())
    }

    fn set_progress_recorder(
        &mut self,
        recorder: Option<spacesuit_core::backend::RuntimeProgressRecorder<KubernetesResourceSet>>,
    ) {
        self.progress = recorder;
    }

    fn collaboration_payload(
        &mut self,
        _resources: Option<&KubernetesResourceSet>,
        _bundle: &spacesuit_collaboration_protocol::payload::Bundle,
        _configuration: &spacesuit_collaboration_protocol::Configuration,
        _generation: u64,
    ) -> Result<spacesuit_collaboration_protocol::payload::Descriptor, ProviderFailure> {
        // K29 requires default-off denial; this runtime does not advertise
        // optional collaboration without the separate G11 qualification.
        Err(failure(
            KubernetesReason::UnsupportedCapability,
            "optional collaboration is unavailable on this runtime",
        )
        .into())
    }
    fn collaboration_hub(
        &mut self,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError> {
        self.collaboration_hub_request(action, body)
    }
    fn hub_request(
        &mut self,
        _access: RuntimeHubAccess,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError> {
        self.request_hub(action, body)
    }
    fn restore_hub_attachment(
        &mut self,
        resources: &KubernetesResourceSet,
    ) -> Result<(), ProviderFailure> {
        let (_, _, network) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        if resources.private_control_ingress().is_none()
            || self.client.hub_ingress(&self.deployment)?
                != network.binding.bindings.private_control_ingress
        {
            return Err(failure(
                KubernetesReason::AdmissionFailed,
                "current Radio ingress source differs from the admitted environment",
            )
            .into());
        }
        Ok(())
    }
    fn restore_environment_ssh(
        &mut self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        desktop_key: Option<&[u8]>,
        radio_key: Option<&[u8]>,
        generation: u64,
        expected: &RuntimeSshReady,
    ) -> Result<RuntimeSshReady, ProviderFailure> {
        KubernetesRuntimeProvider::restore_environment_ssh(
            self,
            resources,
            process,
            desktop_key,
            radio_key,
            generation,
            expected,
        )
        .map_err(Into::into)
    }
    fn confirm_runtime(
        &mut self,
        resources: &KubernetesResourceSet,
        expected: &CodexRuntimeIdentity,
    ) -> Result<bool, ProviderFailure> {
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        Ok(self.active_runtime(resources, &selected)? == *expected)
    }
    fn publish_live_auth_view(
        &mut self,
        resources: &KubernetesResourceSet,
        mount: &spacesuit_core::projections::ProjectionMount,
    ) -> Result<(), ProviderFailure> {
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        self.client
            .observe_auth_source(&self.deployment, &selected, mount)
            .map_err(Into::into)
    }
    fn runtime_is_quiescent(
        &mut self,
        resources: &KubernetesResourceSet,
    ) -> Result<bool, ProviderFailure> {
        self.codex_runtime_is_quiescent(resources)
            .map_err(Into::into)
    }
    fn open_transport(
        &mut self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        access: RuntimeTransportAccess,
    ) -> Result<Box<dyn RuntimeConnection>, ProviderFailure> {
        Ok(Box::new(
            self.open_codex_transport(resources, process, access)?,
        ))
    }
    fn validate_transport(
        &mut self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
    ) -> Result<(), ProviderFailure> {
        self.codex_process_lifetime(resources, process)
            .map(|_| ())
            .map_err(Into::into)
    }
    fn retained_transport_matches(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
    ) -> bool {
        resources.running()
            && resources.primary_ownership().resource_id == process.primary_container_id
            && process.running
            && process.process_generation > 0
            && process.pid.is_some_and(|pid| pid > 0)
            && resources.target_fingerprint() == self.target.fingerprint()
            && resources.physical().is_some_and(|physical| {
                physical.primary.complete
                    && spacesuit_admission_supervisor::app_server_socket(
                        physical.primary.admission_nonce_digest.as_str(),
                    )
                    .is_ok_and(|socket| socket == process.socket_path)
            })
    }
    fn realize(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: RuntimeWorkspaceRequest<KubernetesResourceSet>,
    ) -> Effect<KubernetesResourceSet> {
        self.realize_environment(effect, &request)
    }
    fn reconcile_projection_files(
        &mut self,
        resources: &KubernetesResourceSet,
        previous: &[ProjectionFileRecord],
        files: Vec<ProjectionFile>,
    ) -> Result<Vec<ProjectionFileRecord>, ProviderFailure> {
        KubernetesRuntimeProvider::reconcile_projection_files(self, resources, previous, files)
    }
    fn publish_context_injection(
        &mut self,
        resources: &KubernetesResourceSet,
        files: Vec<ContextInjectionFile>,
    ) -> Result<(), ProviderFailure> {
        KubernetesRuntimeProvider::publish_context_injection(self, resources, files)
    }
    fn reconcile_codex_managed_requirements(
        &mut self,
        resources: &KubernetesResourceSet,
        requirements: Option<PreparedManagedCodexRequirements>,
    ) -> Result<(), ProviderFailure> {
        KubernetesRuntimeProvider::reconcile_codex_managed_requirements(
            self,
            resources,
            requirements,
        )
    }
    fn supports_launch_input_batch(&self, resources: &KubernetesResourceSet) -> bool {
        resources.mode() == PrivilegeMode::Default
    }
    fn publish_launch_inputs(
        &mut self,
        resources: &KubernetesResourceSet,
        inputs: spacesuit_core::projections::materialize::LaunchInputs,
    ) -> Result<(), ProviderFailure> {
        KubernetesRuntimeProvider::publish_launch_inputs(self, resources, inputs)
    }
    fn authentication_matches(
        &mut self,
        resources: &KubernetesResourceSet,
        snapshot: &AuthenticationSnapshot,
    ) -> Result<bool, ProviderFailure> {
        KubernetesRuntimeProvider::authentication_matches(self, resources, snapshot)
    }
    fn has_authentication(
        &mut self,
        resources: &KubernetesResourceSet,
    ) -> Result<bool, ProviderFailure> {
        KubernetesRuntimeProvider::has_authentication(self, resources)
    }
    fn publish_authentication(
        &mut self,
        resources: &KubernetesResourceSet,
        snapshot: AuthenticationSnapshot,
    ) -> Result<(), ProviderFailure> {
        KubernetesRuntimeProvider::publish_authentication(self, resources, snapshot)
    }
    fn publish_generated(
        &mut self,
        resources: &KubernetesResourceSet,
        files: Vec<ProjectionFile>,
    ) -> Result<(), ProviderFailure> {
        KubernetesRuntimeProvider::publish_generated(self, resources, files)
    }
    fn discover_app_server(
        &mut self,
        resources: &KubernetesResourceSet,
        instance: &Id,
        expected: &Digest,
    ) -> Result<Option<AppServerProcess>, ProviderFailure> {
        let (runtime, process) = self.inspect_codex_process(resources, instance)?;
        if &runtime.runtime_digest != expected {
            return Err(invalid().into());
        }
        Ok(process)
    }
    fn inspect_app_server_runtime(
        &mut self,
        resources: &KubernetesResourceSet,
        instance: &Id,
    ) -> Result<(CodexRuntimeIdentity, Option<AppServerProcess>), ProviderFailure> {
        self.inspect_codex_process(resources, instance)
            .map_err(Into::into)
    }
    fn observe_running_app_server(
        &mut self,
        resources: &KubernetesResourceSet,
        instance: &Id,
        runtime: &Digest,
        generation: u64,
    ) -> Result<Option<AppServerProcess>, ProviderFailure> {
        KubernetesRuntimeProvider::observe_running_app_server(
            self, resources, instance, runtime, generation,
        )
        .map_err(Into::into)
    }
    fn start_environment_ssh(
        &mut self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        desktop: Option<&[u8]>,
        radio: Option<(&[u8], u64)>,
    ) -> Result<RuntimeSshReady, ProviderFailure> {
        KubernetesRuntimeProvider::start_environment_ssh(self, resources, process, desktop, radio)
            .map_err(Into::into)
    }
    fn discover(&mut self) -> Result<KubernetesDiscovery, ProviderFailure> {
        self.client
            .discover_runtime(&self.deployment)
            .map_err(Into::into)
    }
    fn complete_storage_transfer(
        &mut self,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, ProviderFailure> {
        KubernetesRuntimeProvider::complete_storage_transfer(self, resources).map_err(Into::into)
    }
    fn observe_cleanup_resources(
        &mut self,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, ProviderFailure> {
        KubernetesRuntimeProvider::observe_cleanup_resources(self, resources).map_err(Into::into)
    }
    fn observe_recovery(
        &mut self,
        request: AppServerRequest<KubernetesResourceSet>,
    ) -> Result<RuntimeRecoveryObservation<KubernetesResourceSet>, ProviderFailure> {
        if request.resources.running() {
            self.observe_recovery_protection(&request.resources, Some(&request))
        } else {
            self.observe_cleanup_resources_with_programs(&request.resources, None, Some(&request))
        }
        .map_err(Into::into)
    }
    fn observe_protection(
        &mut self,
        resources: &KubernetesResourceSet,
    ) -> Result<KubernetesResourceSet, ProviderFailure> {
        KubernetesRuntimeProvider::observe_protection(self, resources).map_err(Into::into)
    }
    fn remaining_resources(
        &mut self,
        resources: &KubernetesResourceSet,
    ) -> Result<Vec<ResourceObservation>, ProviderFailure> {
        KubernetesRuntimeProvider::remaining_resources(self, resources).map_err(Into::into)
    }
    fn preview_creation_resources(
        &mut self,
        project: &Id,
        instance: &EnvironmentInstanceId,
        effects: &[(Id, Id)],
    ) -> Result<Vec<OwnershipProof>, ProviderFailure> {
        KubernetesRuntimeProvider::preview_creation_resources(self, project, instance, effects)
            .map_err(Into::into)
    }
    fn remove_creation_resources(
        &mut self,
        project: &Id,
        instance: &EnvironmentInstanceId,
        effects: &[(Id, Id)],
        progress: Option<&KubernetesResourceSet>,
    ) -> Result<(), ProviderFailure> {
        KubernetesRuntimeProvider::remove_creation_resources(
            self, project, instance, effects, progress,
        )
        .map_err(Into::into)
    }
    fn fresh_resources_absent(
        &mut self,
        project: &Id,
        environment: &Id,
    ) -> Result<bool, ProviderFailure> {
        KubernetesRuntimeProvider::fresh_resources_absent(self, project, environment)
            .map_err(Into::into)
    }
    fn process_lifetime(
        &mut self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
    ) -> Result<ProcessLifetime, ProviderFailure> {
        self.codex_process_lifetime(resources, process)
            .map_err(Into::into)
    }
    fn capture_codex_drain(
        &mut self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
    ) -> Result<DrainIdentity, ProviderFailure> {
        KubernetesRuntimeProvider::capture_codex_drain(self, resources, process).map_err(Into::into)
    }
    fn drain_codex(
        &mut self,
        resources: &KubernetesResourceSet,
        drain: &DrainIdentity,
    ) -> Result<bool, ProviderFailure> {
        KubernetesRuntimeProvider::drain_codex(self, resources, drain).map_err(Into::into)
    }
    fn prepare_runtime_package(
        &mut self,
        resources: &KubernetesResourceSet,
        package: &PreparedPackage,
        archive: Vec<u8>,
    ) -> Result<(), ProviderFailure> {
        self.prepare_codex_package(resources, package, archive)
            .map_err(Into::into)
    }
    fn activate_prepared_runtime(
        &mut self,
        resources: &KubernetesResourceSet,
        package: &PreparedPackage,
    ) -> Result<CodexRuntimeIdentity, ProviderFailure> {
        self.publish_codex_package(resources, package)
            .map_err(Into::into)
    }

    fn inspect(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: KubernetesResourceSet,
    ) -> Effect<KubernetesResourceSet> {
        let request = self.effect_request(effect, &resources, ProviderOperation::Inspect, None)?;
        let observed = self.observe_environment(&resources)?;
        let absent = self.stopped_pod_observation(&observed)?;
        self.effect_response(&request, &observed, observed.clone(), absent)
            .map_err(Into::into)
    }
    fn start_compute(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: KubernetesResourceSet,
    ) -> Effect<KubernetesResourceSet> {
        let request = self.effect_request(effect, &resources, ProviderOperation::Start, None)?;
        let observed = self.start_environment(effect, &resources)?;
        self.effect_response(&request, &observed, observed.clone(), Vec::new())
            .map_err(Into::into)
    }
    fn stop_compute(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: KubernetesResourceSet,
    ) -> Effect<KubernetesResourceSet> {
        let request = self.effect_request(effect, &resources, ProviderOperation::Stop, None)?;
        let observed = self.stop_environment(effect, &resources)?;
        let absent = self.stopped_pod_observation(&observed)?;
        self.effect_response(&request, &observed, observed.clone(), absent)
            .map_err(Into::into)
    }
    fn inspect_runtime(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: KubernetesResourceSet,
    ) -> Effect<CodexRuntimeIdentity> {
        let request = self.effect_request(effect, &resources, ProviderOperation::Inspect, None)?;
        let (selected, _, _) = self.current_primary(&resources, RuntimeTransportAccess::New)?;
        let runtime = self.active_runtime(&resources, &selected)?;
        self.effect_response(&request, &resources, runtime, Vec::new())
            .map_err(Into::into)
    }
    fn inspect_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        input: AppServerRequest<KubernetesResourceSet>,
    ) -> Effect<AppServerProcess> {
        let request =
            self.effect_request(effect, &input.resources, ProviderOperation::Inspect, None)?;
        let (runtime, process) =
            self.inspect_codex_process(&input.resources, &input.instance_id)?;
        if runtime.runtime_digest != input.runtime_digest
            || process
                .as_ref()
                .is_some_and(|process| process.process_generation != input.process_generation)
        {
            return Err(invalid().into());
        }
        let nonce = input
            .resources
            .physical()
            .ok_or_else(invalid)?
            .primary
            .admission_nonce_digest
            .as_str();
        let process = process.unwrap_or(AppServerProcess {
            app_server_instance_id: input.instance_id,
            process_generation: input.process_generation,
            primary_container_id: input.resources.primary_ownership().resource_id.clone(),
            socket_path: spacesuit_admission_supervisor::app_server_socket(nonce)
                .map_err(|_| invalid())?,
            pid: None,
            running: false,
            runtime_digest: runtime.runtime_digest,
        });
        self.effect_response(&request, &input.resources, process, Vec::new())
            .map_err(Into::into)
    }
    fn start_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        input: AppServerRequest<KubernetesResourceSet>,
    ) -> Effect<AppServerProcess> {
        let request =
            self.effect_request(effect, &input.resources, ProviderOperation::Reconcile, None)?;
        let process = self.set_codex_running(effect, &input, true)?;
        let observed = self
            .observe_environment(&input.resources)
            .map_err(after_mutation)?;
        self.effect_response(&request, &observed, process, Vec::new())
            .map_err(Into::into)
    }
    fn stop_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        input: AppServerRequest<KubernetesResourceSet>,
    ) -> Effect<AppServerProcess> {
        let request =
            self.effect_request(effect, &input.resources, ProviderOperation::Reconcile, None)?;
        let process = self.set_codex_running(effect, &input, false)?;
        let observed = self
            .observe_environment(&input.resources)
            .map_err(after_mutation)?;
        self.effect_response(&request, &observed, process, Vec::new())
            .map_err(Into::into)
    }
    fn exec(
        &mut self,
        effect: &RuntimeEffect<'_>,
        input: CapturedExecRequest<KubernetesResourceSet>,
    ) -> Effect<CapturedExecResult> {
        let request =
            self.effect_request(effect, &input.resources, ProviderOperation::Transport, None)?;
        let (selected, _, _) =
            self.current_primary(&input.resources, RuntimeTransportAccess::New)?;
        let output = self.captured(
            &selected,
            &input.argv,
            zeroize::Zeroizing::default(),
            4 * 1024 * 1024,
            Duration::from_secs(120),
        )?;
        self.effect_response(&request, &input.resources, output, Vec::new())
            .map_err(Into::into)
    }
    fn activate_runtime_package(
        &mut self,
        effect: &RuntimeEffect<'_>,
        input: CodexUpdateRequest<KubernetesResourceSet>,
    ) -> Effect<RuntimePackageActivation> {
        let request =
            self.effect_request(effect, &input.resources, ProviderOperation::Reconcile, None)?;
        if input.resources.defers_runtime_activation()
            || !self.codex_runtime_is_quiescent(&input.resources)?
        {
            let reason = "Codex update requires an idle default environment";
            let mut response = self.effect_response(
                &request,
                &input.resources,
                RuntimePackageActivation::Refused {
                    reason: reason.into(),
                },
                Vec::new(),
            )?;
            // No requested effect occurred. The shared updater recognizes this
            // definitive refusal and preserves the current runtime as deferred.
            response.envelope = ProviderResponseEnvelope::new(
                &request,
                ProviderStatus::Failed,
                Vec::new(),
                response.envelope.observed_at.clone(),
                Some(ProviderError {
                    code: Id::new(KubernetesReason::StateIncompatible.as_str())
                        .map_err(|_| invalid())?,
                    category: ProviderErrorCategory::Prerequisite,
                    message: reason.into(),
                    retryable: false,
                    safe_actions: Vec::new(),
                }),
                &response.extension,
            )
            .map_err(|_| invalid())?;
            return Ok(response);
        }
        let target = match input.architecture {
            spacesuit_core::operations::TargetArchitecture::Amd64 => "x86_64-unknown-linux-musl",
            spacesuit_core::operations::TargetArchitecture::Arm64 => "aarch64-unknown-linux-musl",
        };
        let candidate = PreparedPackage {
            current: input.previous,
            release: OfficialCodexRelease {
                package_url: format!(
                    "https://github.com/openai/codex/releases/download/rust-v{}/codex-package-{target}.tar.gz",
                    input.release
                ),
                release: input.release,
                architecture: input.architecture,
                package_digest: input.package_digest,
            },
        };
        self.prepare_codex_package(&input.resources, &candidate, input.archive)?;
        let runtime = self.publish_codex_package(&input.resources, &candidate)?;
        let observed = self
            .observe_environment(&input.resources)
            .map_err(after_mutation)?;
        self.effect_response(
            &request,
            &observed,
            RuntimePackageActivation::Active(runtime),
            Vec::new(),
        )
        .map_err(Into::into)
    }
    fn remove_resources(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: KubernetesResourceSet,
        preview: &DestructivePreview,
        authorization: Id,
    ) -> Effect<Vec<DeletionObservation>> {
        self.remove_environment_resources(effect, &resources, preview, authorization)
            .map_err(Into::into)
    }
}

impl KubernetesRuntimeProvider {
    fn stopped_pod_observation(
        &self,
        resources: &KubernetesResourceSet,
    ) -> Result<Vec<KubernetesDeletionObservation>, KubernetesError> {
        if !resources.compute_stopped() {
            return Ok(Vec::new());
        }
        let pod = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        if self
            .client
            .inspect_resource(&self.deployment, pod)?
            .is_some()
        {
            return Err(invalid());
        }
        Ok(vec![KubernetesDeletionObservation {
            resource: pod.clone(),
            outcome: DeletionOutcome::Absent,
            observed_at: timestamp()?,
        }])
    }
}
