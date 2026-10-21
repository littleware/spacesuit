//! Physical Codex control under the shared launch/update owner. Deliberate
//! runtime drains preserve the admitted Pod; process generations fence replay.
use super::*;
use k8s_openapi::api::{apps::v1::StatefulSet, core::v1::Pod};
use kube::Api;
use spacesuit_admission_supervisor::{
    AdmissionState, EXECUTABLE, Inspection, RuntimeStartRequest, RuntimeStopRequest,
    app_server_socket,
};
use spacesuit_core::{
    backend::{AppServerRequest, RuntimeTransportAccess},
    codex::{
        AppServerProcess, CodexRuntimeIdentity, DrainIdentity, ProcessLifetime, process as shared,
    },
    host_control::WorkloadGate,
    operations::EnvironmentStatusObservation,
};
use zeroize::Zeroizing;

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;

fn incomplete() -> KubernetesError {
    failure(
        KubernetesReason::AdmissionFailed,
        "current admitted boot or Codex process does not match",
    )
}

fn require_retained_admission(resources: &KubernetesResourceSet) -> Result<(), KubernetesError> {
    if resources.protection_requires_stop()
        || !resources
            .admission_snapshot()
            .is_some_and(|admission| admission.observation.allows(WorkloadGate::AttachOrExec))
    {
        return Err(incomplete());
    }
    Ok(())
}

fn validate_retained_exec(
    resources: &KubernetesResourceSet,
    arguments: &[String],
) -> Result<(), KubernetesError> {
    spacesuit_core::backend::CapturedExecRequest::new(resources.clone(), arguments.to_vec())
        .map_err(|_| incomplete())?;
    require_retained_admission(resources)
}

fn require_expected_process(
    resources: &KubernetesResourceSet,
    instance: &Id,
    generation: u64,
) -> Result<(), KubernetesError> {
    if generation == 0 || instance.as_str() != format!("app-server-{}", resources.environment_id())
    {
        return Err(incomplete());
    }
    Ok(())
}

fn matches_boot(resources: &KubernetesResourceSet, primary: &Inspection) -> bool {
    resources.physical().is_some_and(|saved| {
        primary.admission_nonce_digest == saved.primary.admission_nonce_digest.as_str()
            && primary.supervisor_identity_digest
                == saved.primary.supervisor_identity_digest.as_str()
    })
}

fn require_primary_access(
    resources: &KubernetesResourceSet,
    primary: &Inspection,
    access: RuntimeTransportAccess,
) -> Result<(), KubernetesError> {
    if primary.state != AdmissionState::Open
        || !primary.complete
        || !matches_boot(resources, primary)
        || access == RuntimeTransportAccess::Retained && primary.process_generation == 0
    {
        return Err(incomplete());
    }
    Ok(())
}

fn retained_process(
    resources: &KubernetesResourceSet,
    instance: &Id,
    runtime: &Digest,
    generation: u64,
    primary: &Inspection,
) -> Result<Option<AppServerProcess>, KubernetesError> {
    require_expected_process(resources, instance, generation)?;
    if primary.process_generation != generation {
        return Err(incomplete());
    }
    KubernetesRuntimeProvider::process_observation(resources, instance, runtime, primary)
}

impl KubernetesRuntimeProvider {
    pub fn spawn_tty_free_exec(
        &self,
        resources: &KubernetesResourceSet,
        arguments: &[String],
    ) -> Result<crate::transport::NativeExecution, KubernetesError> {
        validate_retained_exec(resources, arguments)?;
        let physical = resources.physical().ok_or_else(incomplete)?;
        let selected = self.selected(resources)?;
        crate::transport::NativeExecution::open_after_selection(
            &self.client,
            &self.deployment,
            &selected,
            physical.primary.admission_nonce_digest.as_str(),
            physical.primary.supervisor_identity_digest.as_str(),
            arguments,
        )
    }

    pub fn spawn_configured_exec(
        &self,
        request: &AppServerRequest<KubernetesResourceSet>,
        arguments: &[String],
    ) -> Result<Option<crate::transport::NativeExecution>, KubernetesError> {
        let resources = &request.resources;
        validate_retained_exec(resources, arguments)?;
        require_expected_process(resources, &request.instance_id, request.process_generation)?;
        let physical = resources.physical().ok_or_else(incomplete)?;
        self.check_target(resources)?;
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let Some(selected) = self.select_primary_or_stopped(resources, &observation)? else {
            observation.finish()?;
            return Ok(None);
        };
        crate::transport::NativeExecution::open_configured_after_selection(
            &self.client,
            &self.deployment,
            &selected,
            physical.primary.admission_nonce_digest.as_str(),
            physical.primary.supervisor_identity_digest.as_str(),
            request.process_generation,
            request.runtime_digest.as_str(),
            arguments,
        )
    }

    pub fn spawn_headless_codex(
        &self,
        resources: &KubernetesResourceSet,
        runtime: &CodexRuntimeIdentity,
        arguments: &[String],
    ) -> Result<crate::transport::NativeExecution, KubernetesError> {
        require_retained_admission(resources)?;
        let (selected, primary, _) =
            self.current_primary(resources, RuntimeTransportAccess::Retained)?;
        if self.active_runtime(resources, &selected)? != *runtime {
            return Err(incomplete());
        }
        let mut argv = vec![runtime.installed_path.clone()];
        argv.extend_from_slice(arguments);
        spacesuit_core::backend::CapturedExecRequest::new(resources.clone(), argv.clone())
            .map_err(|_| incomplete())?;
        crate::transport::NativeExecution::open(
            &self.client,
            &self.deployment,
            &selected,
            &primary.admission_nonce_digest,
            &primary.supervisor_identity_digest,
            &argv,
        )
    }

    pub fn observe_running_app_server(
        &self,
        resources: &KubernetesResourceSet,
        instance: &Id,
        runtime: &Digest,
        generation: u64,
    ) -> Result<Option<AppServerProcess>, KubernetesError> {
        require_retained_admission(resources)?;
        require_expected_process(resources, instance, generation)?;
        self.check_target(resources)?;
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let Some(selected) = self.select_primary_or_stopped(resources, &observation)? else {
            observation.finish()?;
            return Ok(None);
        };
        let (_, primary, _) = self.inspect_selected_primary(
            resources,
            RuntimeTransportAccess::Retained,
            None,
            selected,
            &observation,
        )?;
        let process = retained_process(resources, instance, runtime, generation, &primary)?;
        observation.finish()?;
        Ok(process)
    }

    fn select_primary_or_stopped(
        &self,
        resources: &KubernetesResourceSet,
        observation: &crate::transport::ReadObservation<'_>,
    ) -> Result<Option<PodSelection>, KubernetesError> {
        let recorded = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        match observation.pod(recorded)? {
            Some(pod) => self.select_owned_pod(resources, pod).map(Some),
            None => {
                let pods: Api<Pod> = Api::namespaced(
                    self.client.api.clone(),
                    self.deployment.workload_namespace.name.as_str(),
                );
                self.confirm_stopped_compute(resources, &pods)?;
                Ok(None)
            }
        }
    }

    fn confirm_stopped_compute(
        &self,
        resources: &KubernetesResourceSet,
        pods: &Api<Pod>,
    ) -> Result<(), KubernetesError> {
        let workload = handle(resources, ResourceKind::StatefulSet, ResourceScope::Compute)?;
        let workloads: Api<StatefulSet> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let current = self.client.call(
            "observe stopped environment workload",
            false,
            workloads.get(workload.name.as_str()),
        )?;
        workload.observe(&self.deployment, &current.metadata)?;
        let recorded = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        if current.spec.as_ref().and_then(|spec| spec.replicas) != Some(0)
            || self
                .client
                .call(
                    "confirm stopped environment Pod absence",
                    false,
                    pods.get_opt(recorded.name.as_str()),
                )?
                .is_some()
        {
            return Err(incomplete());
        }
        Ok(())
    }

    pub fn observe_environment_status(
        &self,
        request: &AppServerRequest<KubernetesResourceSet>,
    ) -> Result<EnvironmentStatusObservation, KubernetesError> {
        if request.process_generation == 0 {
            return Err(incomplete());
        }
        let resources = &request.resources;
        self.check_target(resources)?;
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let recorded = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        let pods: Api<Pod> = Api::namespaced(
            self.client.api.clone(),
            self.deployment.workload_namespace.name.as_str(),
        );
        let pod = observation.pod(recorded)?;
        let Some(pod) = pod else {
            self.confirm_stopped_compute(resources, &pods)?;
            observation.finish()?;
            return Ok(EnvironmentStatusObservation {
                observed_at: jiff::Timestamp::now().to_string(),
                compute_running: false,
                app_server_running: Some(false),
            });
        };
        resources.physical().ok_or_else(incomplete)?;
        let selected = self.select_owned_pod(resources, pod)?;
        let app_server_running = match self.supervisor_in(&selected, &observation) {
            Ok(primary) => {
                if !matches_boot(resources, &primary)
                    || primary.process_generation != request.process_generation
                {
                    return Err(incomplete());
                }
                primary
                    .complete
                    .then(|| {
                        retained_process(
                            resources,
                            &request.instance_id,
                            &request.runtime_digest,
                            request.process_generation,
                            &primary,
                        )
                        .map(|process| process.is_some())
                    })
                    .transpose()?
            }
            Err(_) => {
                observation.check_pod(&selected)?;
                None
            }
        };
        observation.finish()?;
        Ok(EnvironmentStatusObservation {
            observed_at: jiff::Timestamp::now().to_string(),
            compute_running: true,
            app_server_running,
        })
    }

    fn process_command(
        &self,
        selected: &PodSelection,
        argv: Vec<String>,
    ) -> Result<Zeroizing<Vec<u8>>, KubernetesError> {
        let output = self.captured(
            selected,
            &argv,
            Zeroizing::default(),
            96 * 1024,
            Duration::from_secs(5),
        )?;
        let stdout = Zeroizing::new(output.stdout);
        let stderr = Zeroizing::new(output.stderr);
        if output.exit_code != Some(0) || !stderr.is_empty() {
            return Err(incomplete());
        }
        Ok(stdout)
    }

    fn process_inventory(
        &self,
        selected: &PodSelection,
    ) -> Result<(Vec<shared::ObservedAppServer>, Vec<u32>), KubernetesError> {
        let output = self.process_command(
            selected,
            ["/usr/bin/ps", "--no-headers", "-eo", "pid,args"]
                .map(str::to_owned)
                .into(),
        )?;
        shared::parse_app_servers(&output).map_err(|_| incomplete())
    }

    fn proxy_lifetime(
        &self,
        selected: &PodSelection,
        pid: u32,
        start: Option<u64>,
        socket: &str,
        close: bool,
    ) -> Result<ProcessLifetime, KubernetesError> {
        let output = self.process_command(
            selected,
            [
                "/bin/sh",
                "-c",
                shared::CODEX_PROCESS_ACTION_SCRIPT,
                "spacesuit-codex-process",
                spacesuit_admission_supervisor::CODEX_EXECUTABLE,
                &pid.to_string(),
                &start.map(|value| value.to_string()).unwrap_or_default(),
                "proxy",
                socket,
                if close { "close" } else { "observe" },
            ]
            .map(str::to_owned)
            .into(),
        )?;
        let start_time = std::str::from_utf8(&output)
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok())
            .filter(|value| *value > 0)
            .ok_or_else(incomplete)?;
        Ok(ProcessLifetime { pid, start_time })
    }

    pub fn capture_codex_drain(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
    ) -> Result<DrainIdentity, KubernetesError> {
        let listener = self.codex_process_lifetime(resources, process)?;
        let (selected, _, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        let (listeners, proxies) = self.process_inventory(&selected)?;
        let expected = shared::ObservedAppServer {
            pid: listener.pid,
            socket_path: process.socket_path.clone(),
        };
        if listeners.as_slice() != [expected.clone()] || proxies.len() > 128 {
            return Err(incomplete());
        }
        let mut captured = Vec::new();
        for pid in proxies {
            let output = self.process_command(
                &selected,
                [
                    "/bin/sh",
                    "-c",
                    shared::APP_SERVER_PROXY_OBSERVATION_SCRIPT,
                    "spacesuit-codex-proxy",
                    spacesuit_admission_supervisor::CODEX_EXECUTABLE,
                    &pid.to_string(),
                    &listener.pid.to_string(),
                    &process.socket_path,
                ]
                .map(str::to_owned)
                .into(),
            )?;
            if !shared::app_server_proxy_peer_matches(&output, pid, &expected) {
                return Err(incomplete());
            }
            captured.push(self.proxy_lifetime(
                &selected,
                pid,
                None,
                &process.socket_path,
                false,
            )?);
        }
        if self.codex_process_lifetime(resources, process)? != listener {
            return Err(incomplete());
        }
        Ok(DrainIdentity {
            process: process.clone(),
            listener,
            proxies: captured,
        })
    }

    pub fn drain_codex(
        &self,
        resources: &KubernetesResourceSet,
        drain: &DrainIdentity,
    ) -> Result<bool, KubernetesError> {
        let (selected, primary, _) =
            self.current_primary(resources, RuntimeTransportAccess::New)?;
        if drain.process.primary_container_id != resources.primary_ownership().resource_id
            || drain.process.process_generation != primary.process_generation
            || drain.process.socket_path
                != app_server_socket(&primary.admission_nonce_digest).map_err(|_| incomplete())?
        {
            return Err(incomplete());
        }
        let (listeners, proxies) = self.process_inventory(&selected)?;
        match listeners.as_slice() {
            [listener]
                if listener.pid == drain.listener.pid
                    && listener.socket_path == drain.process.socket_path =>
            {
                if self.codex_process_lifetime(resources, &drain.process)? != drain.listener {
                    return Err(incomplete());
                }
                let request = AppServerRequest::new(
                    resources.clone(),
                    drain.process.app_server_instance_id.clone(),
                    drain.process.process_generation,
                    drain.process.runtime_digest.clone(),
                )
                .map_err(|_| incomplete())?;
                self.change_codex_process(&request, false)?;
                Ok(false)
            }
            [] => {
                for pid in proxies {
                    let lifetime = drain
                        .proxies
                        .iter()
                        .find(|lifetime| lifetime.pid == pid)
                        .ok_or_else(incomplete)?;
                    self.proxy_lifetime(
                        &selected,
                        pid,
                        Some(lifetime.start_time),
                        &drain.process.socket_path,
                        true,
                    )
                    .map_err(after_mutation)?;
                }
                self.codex_runtime_is_quiescent(resources)
            }
            _ => Err(incomplete()),
        }
    }

    pub(super) fn current_primary(
        &self,
        resources: &KubernetesResourceSet,
        access: RuntimeTransportAccess,
    ) -> Result<
        (
            PodSelection,
            Inspection,
            spacesuit_core::network_control::KubernetesNetworkObservation,
        ),
        KubernetesError,
    > {
        resources.physical().ok_or_else(incomplete)?;
        self.check_target(resources)?;
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let recorded = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        let pod = observation.pod(recorded)?.ok_or_else(incomplete)?;
        let selected = self.select_owned_pod(resources, pod)?;
        let current =
            self.inspect_selected_primary(resources, access, None, selected, &observation)?;
        if access == RuntimeTransportAccess::New {
            observation.check_pod(&current.0)?;
        }
        observation.finish()?;
        Ok(current)
    }

    pub(super) fn inspect_selected_primary(
        &self,
        resources: &KubernetesResourceSet,
        access: RuntimeTransportAccess,
        programs: Option<&super::boot::MatchedPrograms>,
        selected: PodSelection,
        observation: &crate::transport::ReadObservation<'_>,
    ) -> Result<
        (
            PodSelection,
            Inspection,
            spacesuit_core::network_control::KubernetesNetworkObservation,
        ),
        KubernetesError,
    > {
        let saved = resources.physical().ok_or_else(incomplete)?;
        let primary = self.supervisor_in(&selected, observation)?;
        require_primary_access(resources, &primary, access)?;
        let mut network = saved.network.clone();
        if access == RuntimeTransportAccess::New {
            network = match programs {
                Some(programs) => {
                    super::boot::require_matched_network(&saved.network, programs.primary.clone())?
                }
                None => self.inspect_network_in(&saved.network, observation)?,
            };
            if resources.mode() == PrivilegeMode::Strong {
                self.observe_policy_in(
                    resources,
                    &mut network,
                    observation,
                    programs.and_then(|programs| programs.policy.as_ref()),
                )?;
                if network.policy_services
                    != spacesuit_core::network_control::KubernetesPolicyServices::Healthy
                {
                    return Err(incomplete());
                }
            }
        }
        Ok((selected, primary, network))
    }

    pub(super) fn process_observation(
        resources: &KubernetesResourceSet,
        instance: &Id,
        runtime: &Digest,
        primary: &Inspection,
    ) -> Result<Option<AppServerProcess>, KubernetesError> {
        let process = match primary.app_server_processes.as_slice() {
            [] => return Ok(None),
            [process] if process.runtime_artifact_digest == runtime.as_str() => process,
            _ => return Err(incomplete()),
        };
        Ok(Some(AppServerProcess {
            app_server_instance_id: instance.clone(),
            process_generation: primary.process_generation,
            primary_container_id: resources.primary_ownership().resource_id.clone(),
            socket_path: app_server_socket(&primary.admission_nonce_digest)
                .map_err(|_| incomplete())?,
            pid: Some(process.pid),
            running: true,
            runtime_digest: runtime.clone(),
        }))
    }

    pub fn inspect_codex_process(
        &self,
        resources: &KubernetesResourceSet,
        instance: &Id,
    ) -> Result<(CodexRuntimeIdentity, Option<AppServerProcess>), KubernetesError> {
        resources.physical().ok_or_else(incomplete)?;
        self.check_target(resources)?;
        let observation = crate::transport::ReadObservation::new(&self.client, &self.deployment)?;
        let recorded = handle(resources, ResourceKind::Pod, ResourceScope::Compute)?;
        let pod = observation.pod(recorded)?.ok_or_else(incomplete)?;
        let selected = self.select_owned_pod(resources, pod)?;
        let (selected, primary, _) = self.inspect_selected_primary(
            resources,
            RuntimeTransportAccess::New,
            None,
            selected,
            &observation,
        )?;
        let runtime = self.active_runtime_in(resources, &selected, &observation)?;
        let process =
            Self::process_observation(resources, instance, &runtime.runtime_digest, &primary)?;
        observation.check_pod(&selected)?;
        observation.finish()?;
        Ok((runtime, process))
    }

    pub fn codex_process_lifetime(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
    ) -> Result<ProcessLifetime, KubernetesError> {
        let (_, primary, _) = self.current_primary(resources, RuntimeTransportAccess::New)?;
        self.observed_codex_process_lifetime(resources, process, &primary)
    }

    pub(super) fn observed_codex_process_lifetime(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        primary: &Inspection,
    ) -> Result<ProcessLifetime, KubernetesError> {
        if Self::process_observation(
            resources,
            &process.app_server_instance_id,
            &process.runtime_digest,
            primary,
        )?
        .as_ref()
            != Some(process)
        {
            return Err(incomplete());
        }
        let observed = &primary.app_server_processes[0];
        Ok(ProcessLifetime {
            pid: observed.pid,
            start_time: observed.start_time_ticks,
        })
    }

    pub fn open_codex_transport(
        &self,
        resources: &KubernetesResourceSet,
        process: &AppServerProcess,
        access: RuntimeTransportAccess,
    ) -> Result<KubernetesStream, KubernetesError> {
        let (selected, primary, _) = self.current_primary(resources, access)?;
        if Self::process_observation(
            resources,
            &process.app_server_instance_id,
            &process.runtime_digest,
            &primary,
        )?
        .as_ref()
            != Some(process)
        {
            return Err(incomplete());
        }
        self.client.exec_stream(
            &self.deployment,
            &selected,
            &[
                spacesuit_admission_supervisor::CODEX_EXECUTABLE.into(),
                "app-server".into(),
                "proxy".into(),
                "--sock".into(),
                process.socket_path.clone(),
            ],
            true,
            false,
        )
    }

    pub fn set_codex_running(
        &self,
        effect: &RuntimeEffect<'_>,
        request: &AppServerRequest<KubernetesResourceSet>,
        running: bool,
    ) -> Result<AppServerProcess, KubernetesError> {
        self.effect_request(
            effect,
            &request.resources,
            ProviderOperation::Reconcile,
            None,
        )?;
        self.change_codex_process(request, running)
    }

    fn change_codex_process(
        &self,
        request: &AppServerRequest<KubernetesResourceSet>,
        running: bool,
    ) -> Result<AppServerProcess, KubernetesError> {
        let (selected, primary, _) =
            self.current_primary(&request.resources, RuntimeTransportAccess::New)?;
        let runtime = self.active_runtime(&request.resources, &selected)?;
        if runtime.runtime_digest != request.runtime_digest {
            return Err(incomplete());
        }
        let bytes = if running {
            serde_json::to_vec(&RuntimeStartRequest {
                admission_nonce_digest: primary.admission_nonce_digest.clone(),
                process_generation: request.process_generation,
                runtime_artifact_digest: request.runtime_digest.to_string(),
            })
        } else {
            serde_json::to_vec(&RuntimeStopRequest {
                admission_nonce_digest: primary.admission_nonce_digest.clone(),
                process_generation: request.process_generation,
            })
        }
        .map_err(|_| incomplete())?;
        let result = self.captured(
            &selected,
            &[
                EXECUTABLE.into(),
                if running {
                    "start-runtime".into()
                } else {
                    "stop-runtime".into()
                },
            ],
            Zeroizing::new(bytes),
            1024,
            Duration::from_secs(5),
        )?;
        (|| {
            if result.exit_code != Some(0) {
                return Err(incomplete());
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(8);
            loop {
                let current = self.supervisor(&selected)?;
                if current.admission_nonce_digest != primary.admission_nonce_digest
                    || current.supervisor_identity_digest != primary.supervisor_identity_digest
                    || current.process_generation != request.process_generation
                    || current.state != AdmissionState::Open
                {
                    return Err(incomplete());
                }
                if current.complete {
                    let process = Self::process_observation(
                        &request.resources,
                        &request.instance_id,
                        &request.runtime_digest,
                        &current,
                    )?;
                    if running {
                        if let Some(process) = process {
                            return Ok(process);
                        }
                    } else if process.is_none() {
                        return Ok(AppServerProcess {
                            app_server_instance_id: request.instance_id.clone(),
                            process_generation: request.process_generation,
                            primary_container_id: request
                                .resources
                                .primary_ownership()
                                .resource_id
                                .clone(),
                            socket_path: app_server_socket(&primary.admission_nonce_digest)
                                .map_err(|_| incomplete())?,
                            pid: None,
                            running: false,
                            runtime_digest: request.runtime_digest.clone(),
                        });
                    }
                }
                if std::time::Instant::now() >= deadline {
                    return Err(incomplete());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        })()
        .map_err(after_mutation)
    }
}
