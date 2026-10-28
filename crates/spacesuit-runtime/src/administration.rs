//! Shared bounded administration protocol for runtime installations.
use crate::{ControllerAdminRequest, ControllerAdminResponse};
use spacesuit_core::{
    backend::{LaunchProgressEvent, LaunchProgressObserver, RuntimeResources},
    host_control::HostControlError,
    process::{NativeProcessTermination, SupervisedProcessOutcome, SupervisedTermination},
    runtime_control::{
        MAX_RUNTIME_CONTROLLER_FRAME_BYTES, RuntimeControllerControlRequest,
        RuntimeControllerControlResponse,
    },
};
use zeroize::Zeroizing;

pub trait HubAdministration {
    fn exchange_hub(
        &self,
        action: &'static str,
        body: Zeroizing<Vec<u8>>,
    ) -> Result<Vec<u8>, HostControlError>;
}

impl HubAdministration for spacesuit_provider_docker::DockerRadioSystem {
    fn exchange_hub(
        &self,
        action: &'static str,
        body: Zeroizing<Vec<u8>>,
    ) -> Result<Vec<u8>, HostControlError> {
        self.hub_admin([action], body)
    }
}

pub trait ControllerAdministration {
    type ResourceSet: RuntimeResources;
    fn controller_request(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError>;
    fn controller_request_once(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError>;
    fn exchange_administration(
        &self,
        body: Zeroizing<Vec<u8>>,
        one_shot: bool,
    ) -> Result<SupervisedProcessOutcome, HostControlError>;

    fn controller_admin(
        &self,
        request: &ControllerAdminRequest<Self::ResourceSet>,
    ) -> Result<ControllerAdminResponse<Self::ResourceSet>, HostControlError> {
        decode_controller_admin_response(
            self.exchange_administration(encode_controller_admin(request)?, false)?,
        )
    }

    fn controller_admin_once(
        &self,
        request: &ControllerAdminRequest<Self::ResourceSet>,
    ) -> Result<ControllerAdminResponse<Self::ResourceSet>, HostControlError> {
        decode_controller_admin_response(
            self.exchange_administration(encode_controller_admin(request)?, true)?,
        )
    }

    fn controller_admin_with_progress(
        &self,
        request: &ControllerAdminRequest<Self::ResourceSet>,
        _observer: LaunchProgressObserver,
    ) -> Result<ControllerAdminResponse<Self::ResourceSet>, HostControlError> {
        self.controller_admin(request)
    }
}

impl ControllerAdministration for spacesuit_provider_docker::DockerRadioSystem {
    type ResourceSet = spacesuit_provider_docker::DockerResourceSet;
    fn controller_request(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        spacesuit_provider_docker::DockerRadioSystem::controller_request(self, request)
    }
    fn controller_request_once(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        spacesuit_provider_docker::DockerRadioSystem::controller_request_once(self, request)
    }
    fn exchange_administration(
        &self,
        body: Zeroizing<Vec<u8>>,
        one_shot: bool,
    ) -> Result<SupervisedProcessOutcome, HostControlError> {
        self.exchange_controller_admin(body, one_shot)
    }

    fn controller_admin_with_progress(
        &self,
        request: &ControllerAdminRequest<Self::ResourceSet>,
        observer: LaunchProgressObserver,
    ) -> Result<ControllerAdminResponse<Self::ResourceSet>, HostControlError> {
        let mut records = LaunchProgressRecords::default();
        decode_controller_admin_response(self.exchange_controller_admin_observed(
            encode_controller_admin(request)?,
            false,
            Some(Box::new(move |bytes| records.feed(bytes, &observer))),
        )?)
    }
}

/// Only the helper's closed stage or numeric display records cross this boundary.
/// Other stderr remains in the existing bounded process capture.
#[derive(Default)]
struct LaunchProgressRecords {
    line: Vec<u8>,
    oversized: bool,
}

impl LaunchProgressRecords {
    fn feed(&mut self, bytes: &[u8], observer: &LaunchProgressObserver) {
        const MAX_RECORD_BYTES: usize = 256;
        for byte in bytes {
            if *byte == b'\n' {
                if !self.oversized
                    && let Some(json) = self.line.strip_prefix(
                        spacesuit_provider_docker::radio_system::CONTROLLER_LAUNCH_PROGRESS_PREFIX,
                    )
                    && let Ok(progress) =
                        serde_json::from_slice::<Option<LaunchProgressEvent>>(json)
                    && progress.is_none_or(LaunchProgressEvent::is_valid)
                {
                    observer(progress);
                }
                self.line.clear();
                self.oversized = false;
            } else if !self.oversized {
                if self.line.len() < MAX_RECORD_BYTES {
                    self.line.push(*byte);
                } else {
                    self.line.clear();
                    self.oversized = true;
                }
            }
        }
    }
}

/// Native owner's saved Kubernetes installation. Administration reaches the
/// same shared Controller handlers through its fixed in-Pod socket client.
pub struct KubernetesControllerAdministration {
    client: spacesuit_provider_kubernetes::KubernetesClient,
    deployment: spacesuit_provider_kubernetes::Deployment,
}

impl KubernetesControllerAdministration {
    pub fn for_runtime(
        runtime: &spacesuit_core::operations::NamedRuntime<
            spacesuit_provider_kubernetes::KubernetesTarget,
        >,
    ) -> Result<Self, HostControlError> {
        use spacesuit_core::backend::RuntimeTarget;
        let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
            &runtime.runtime_id,
            "native.kubernetes-connect",
        );
        let connection = runtime.target.connection().ok_or_else(|| {
            HostControlError::invalid("selected runtime has no connection on this machine")
        })?;
        let client = spacesuit_provider_kubernetes::KubernetesClient::connect(connection)?;
        timing.next("native.deployment-read");
        let deployment = client.read_deployment(runtime.target.system_namespace())?;
        let target = spacesuit_provider_kubernetes::KubernetesTarget::new(&deployment, None)?;
        if deployment.runtime_id != runtime.runtime_id
            || target.fingerprint() != runtime.target.fingerprint()
        {
            return Err(HostControlError::invalid(
                "selected runtime installation identity has changed",
            ));
        }
        Ok(Self { client, deployment })
    }

    pub fn client(&self) -> &spacesuit_provider_kubernetes::KubernetesClient {
        &self.client
    }

    pub fn deployment(&self) -> &spacesuit_provider_kubernetes::Deployment {
        &self.deployment
    }

    /// Ordinary native mutations can start the installed service; read-only
    /// status and previews do not create a writer merely to answer a query.
    pub fn ensure_controller(&self) -> Result<(), HostControlError> {
        let response = self.admin_exchange(
            encode_controller_admin(&ControllerAdminRequest::<
                spacesuit_provider_kubernetes::KubernetesResourceSet,
            >::QueryInstallationQuota)?,
            false,
            true,
        )?;
        match decode_controller_admin_response::<
            spacesuit_provider_kubernetes::KubernetesResourceSet,
        >(response)?
        {
            ControllerAdminResponse::InstallationQuota { .. } => Ok(()),
            _ => Err(HostControlError::backend_failure(false)),
        }
    }

    /// Registration may start its owner before the first request; an ordinary
    /// project-name query still leaves a stopped Controller untouched.
    pub(crate) fn check_project_name_for_registration(
        &self,
        project: &crate::PreparedProject,
    ) -> Result<(), HostControlError> {
        let request = ControllerAdminRequest::<
            spacesuit_provider_kubernetes::KubernetesResourceSet,
        >::CheckProjectName {
            project_id: spacesuit_core::host_control::Id::new(project.configuration.project_id())?,
            identity: project.dev_container_attach.clone(),
        };
        let response = self.admin_exchange(encode_controller_admin(&request)?, false, true)?;
        if matches!(
            decode_controller_admin_response::<spacesuit_provider_kubernetes::KubernetesResourceSet>(
                response
            )?,
            ControllerAdminResponse::ProjectNameAvailable
        ) {
            Ok(())
        } else {
            Err(HostControlError::backend_rejected(
                "Controller could not verify the project name",
            ))
        }
    }

    pub fn ensure_hub(&self) -> Result<(), HostControlError> {
        self.client.set_hub_running(&self.deployment, true)?;
        self.wait_service(spacesuit_provider_kubernetes::KubernetesClient::hub_status)
    }

    fn wait_service(
        &self,
        observe: fn(
            &spacesuit_provider_kubernetes::KubernetesClient,
            &spacesuit_provider_kubernetes::Deployment,
        ) -> Result<
            spacesuit_core::backend::RuntimeServiceStatus,
            spacesuit_provider_kubernetes::KubernetesError,
        >,
    ) -> Result<(), HostControlError> {
        use spacesuit_core::backend::RuntimeServiceStatus;
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            match observe(&self.client, &self.deployment)? {
                RuntimeServiceStatus::Healthy => return Ok(()),
                RuntimeServiceStatus::Starting if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(250));
                }
                _ => return Err(HostControlError::backend_failure(true)),
            }
        }
    }

    pub fn connect(
        connection: &spacesuit_provider_kubernetes::RuntimeConnection,
        deployment: spacesuit_provider_kubernetes::Deployment,
    ) -> Result<Self, HostControlError> {
        let client = spacesuit_provider_kubernetes::KubernetesClient::connect(connection)?;
        client.check_installation(&deployment)?;
        Ok(Self { client, deployment })
    }

    fn control_request(
        &self,
        request: &RuntimeControllerControlRequest,
        one_shot: bool,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        let body = Zeroizing::new(
            serde_json::to_vec(request)
                .map_err(|_| HostControlError::provider_contract_mismatch())?,
        );
        if body.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
            return Err(HostControlError::invalid(
                "runtime request exceeds its input bound",
            ));
        }
        let cancellation = spacesuit_core::process::CancellationToken::default();
        let result = if one_shot {
            self.client
                .exchange_controller_request_once(&self.deployment, body, cancellation)?
        } else {
            self.client.exchange_controller_request(
                &self.deployment,
                body,
                matches!(request, RuntimeControllerControlRequest::Runtime { .. }),
                cancellation,
            )?
        };
        if result.stdout.is_empty() || result.stdout.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
            return Err(HostControlError::partial_state());
        }
        let response: RuntimeControllerControlResponse = serde_json::from_slice(&result.stdout)
            .map_err(|_| HostControlError::partial_state())?;
        #[cfg(test)]
        if let RuntimeControllerControlResponse::Runtime { receipt } = &response
            && matches!(receipt.as_ref(), spacesuit_core::runtime_control::RuntimeControllerRemoteReceipt::Retained(receipt) if receipt.error_code.is_some())
        {
            // Retain bounded provider phase metadata for a failed installed
            // fixture without logging its request, credentials or response body.
            for line in String::from_utf8_lossy(&result.stderr)
                .lines()
                .filter(|line| {
                    line.starts_with("spacesuit-phase ")
                        || line.starts_with("spacesuit-diagnostic ")
                })
                .take(160)
            {
                if line.len() <= 1024 {
                    eprintln!("failed-controller-request {line}");
                }
            }
        }
        let failed = matches!(response, RuntimeControllerControlResponse::Failed { .. });
        if result.exit_code.is_none() || failed == (result.exit_code == Some(0)) {
            return Err(HostControlError::partial_state());
        }
        Ok(response)
    }

    fn admin_exchange(
        &self,
        body: Zeroizing<Vec<u8>>,
        one_shot: bool,
        allow_start: bool,
    ) -> Result<SupervisedProcessOutcome, HostControlError> {
        let cancellation = spacesuit_core::process::CancellationToken::default();
        let result = if one_shot {
            self.client
                .exchange_controller_admin_once(&self.deployment, body, cancellation)?
        } else {
            self.client.exchange_controller_admin(
                &self.deployment,
                body,
                allow_start,
                cancellation,
            )?
        };
        // A missing process status leaves mutation completion uncertain even
        // when captured output happens to decode as a successful response.
        let exit_code = result
            .exit_code
            .and_then(|code| u32::try_from(code).ok())
            .ok_or_else(HostControlError::partial_state)?;
        let bytes = (result.stdout.len() + result.stderr.len()) as u64;
        Ok(SupervisedProcessOutcome {
            termination: SupervisedTermination::Natural,
            process: NativeProcessTermination::Exit { exit_code },
            retained_bytes: bytes,
            buffer_high_water_bytes: bytes,
            stdout: result.stdout,
            stderr: result.stderr,
        })
    }
}

impl ControllerAdministration for KubernetesControllerAdministration {
    type ResourceSet = spacesuit_provider_kubernetes::KubernetesResourceSet;
    fn controller_request(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        self.control_request(request, false)
    }

    fn controller_request_once(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        self.control_request(request, true)
    }

    fn controller_admin(
        &self,
        request: &ControllerAdminRequest<Self::ResourceSet>,
    ) -> Result<ControllerAdminResponse<Self::ResourceSet>, HostControlError> {
        let allow_start = !matches!(
            request,
            ControllerAdminRequest::CodexUpdateStatus { .. }
                | ControllerAdminRequest::Inventory
                | ControllerAdminRequest::ExportSource { .. }
                | ControllerAdminRequest::InspectPolicy { .. }
                | ControllerAdminRequest::InspectEnvironment { .. }
                | ControllerAdminRequest::EnvironmentStatus { .. }
                | ControllerAdminRequest::PreviewRemoval { .. }
                | ControllerAdminRequest::QueryLaunch { .. }
                | ControllerAdminRequest::EnvironmentConnection { .. }
                | ControllerAdminRequest::PendingWorkspace { .. }
                | ControllerAdminRequest::CheckProjectName { .. }
                | ControllerAdminRequest::ComparePreparedInputs { .. }
                | ControllerAdminRequest::OpenExec { .. }
                | ControllerAdminRequest::ListProjects
                | ControllerAdminRequest::QueryInstallationQuota
        );
        decode_controller_admin_response(self.admin_exchange(
            encode_controller_admin(request)?,
            false,
            allow_start,
        )?)
    }

    fn exchange_administration(
        &self,
        body: Zeroizing<Vec<u8>>,
        one_shot: bool,
    ) -> Result<SupervisedProcessOutcome, HostControlError> {
        self.admin_exchange(body, one_shot, false)
    }
}

impl HubAdministration for KubernetesControllerAdministration {
    fn exchange_hub(
        &self,
        action: &'static str,
        body: Zeroizing<Vec<u8>>,
    ) -> Result<Vec<u8>, HostControlError> {
        if !matches!(action, "status" | "get-environment" | "get-project-setup") {
            self.ensure_hub()?;
        }
        let result = self.client.exchange_hub_admin(
            &self.deployment,
            action,
            body,
            spacesuit_core::process::CancellationToken::default(),
        )?;
        if result.exit_code != Some(0)
            || result.stdout.len()
                > spacesuit_core::runtime_control::hub_control::MAX_RESPONSE_BYTES
        {
            return Err(HostControlError::partial_state());
        }
        Ok(result.stdout)
    }
}

fn success(outcome: &SupervisedProcessOutcome) -> bool {
    outcome.termination == SupervisedTermination::Natural
        && matches!(
            outcome.process,
            NativeProcessTermination::Exit { exit_code: 0 }
        )
}

fn decode_controller_admin_response<R: RuntimeResources>(
    outcome: SupervisedProcessOutcome,
) -> Result<ControllerAdminResponse<R>, HostControlError> {
    if outcome.stdout.is_empty() || outcome.stdout.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
        return Err(HostControlError::backend_failure(false));
    }
    let response: ControllerAdminResponse<R> = serde_json::from_slice(&outcome.stdout)
        .map_err(|_| HostControlError::backend_failure(false))?;
    let response_succeeded = !matches!(
        response,
        ControllerAdminResponse::Failed { .. } | ControllerAdminResponse::ProjectNameConflict
    );
    if response_succeeded == success(&outcome) {
        if matches!(response, ControllerAdminResponse::ProjectNameConflict) {
            return Err(crate::runtime_control::project_name_conflict());
        }
        Ok(response)
    } else {
        Err(HostControlError::backend_failure(false))
    }
}

fn encode_controller_admin<R: RuntimeResources>(
    request: &ControllerAdminRequest<R>,
) -> Result<Zeroizing<Vec<u8>>, HostControlError> {
    let body = Zeroizing::new(
        serde_json::to_vec(request).map_err(|_| HostControlError::backend_failure(false))?,
    );
    let maximum = if matches!(
        request,
        ControllerAdminRequest::ConfigureCollaboration { .. }
    ) {
        spacesuit_collaboration_protocol::payload::MAX_BUNDLE_BYTES + 1024
    } else if matches!(
        request,
        ControllerAdminRequest::RegisterProject { .. }
            | ControllerAdminRequest::LaunchPrepared { .. }
            | ControllerAdminRequest::SyncGenerated { .. }
            | ControllerAdminRequest::RefreshAuthentication { .. }
    ) {
        crate::MAX_PREPARED_PROJECT_BYTES
    } else {
        MAX_RUNTIME_CONTROLLER_FRAME_BYTES
    };
    if body.is_empty() || body.len() > maximum {
        return Err(HostControlError::invalid(
            "Runtime Controller admin request exceeds its bounded transport",
        ));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    type ControllerAdminRequest =
        crate::ControllerAdminRequest<spacesuit_provider_docker::DockerResourceSet>;
    type ControllerAdminResponse =
        crate::ControllerAdminResponse<spacesuit_provider_docker::DockerResourceSet>;

    use super::*;
    use spacesuit_core::runtime_control::RuntimeControllerControlFailure;

    #[test]
    fn launch_progress_records_are_typed_bounded_and_ignore_other_stderr() {
        use spacesuit_core::backend::{ClonePhase, CloneProgress, LaunchStage};
        use std::sync::{Arc, Mutex};
        let samples = Arc::new(Mutex::new(Vec::new()));
        let observed = Arc::clone(&samples);
        let observer: LaunchProgressObserver = Arc::new(move |sample| {
            observed.lock().unwrap().push(sample);
        });
        let mut records = LaunchProgressRecords::default();
        records.feed(
            b"secret-looking-url https://token@example.test/repository\nspacesuit-launch-pro",
            &observer,
        );
        records.feed(
            b"gress {\"kind\":\"stage\",\"value\":\"cloning-repository\"}\r\n",
            &observer,
        );
        let clone = LaunchProgressEvent::Clone(CloneProgress {
            phase: ClonePhase::Receiving,
            completed: 2,
            total: 4,
        });
        records.feed(
            spacesuit_provider_docker::radio_system::CONTROLLER_LAUNCH_PROGRESS_PREFIX,
            &observer,
        );
        records.feed(&serde_json::to_vec(&clone).unwrap(), &observer);
        records.feed(b"\n", &observer);
        for invalid in [
            serde_json::json!({"kind":"clone","value":{"phase":"receiving","completed":5,"total":4}}),
            serde_json::json!({"kind":"clone","value":{"phase":"resolving","completed":0,"total":0}}),
            serde_json::json!({"kind":"clone","value":{"phase":"other","completed":1,"total":2}}),
            serde_json::json!({"kind":"clone","value":{"phase":"receiving","completed":1,"total":2,"path":"private"}}),
            serde_json::json!({"kind":"stage","value":"private-url"}),
            serde_json::json!({"kind":"stage","value":"starting-codex","path":"private"}),
        ] {
            records.feed(
                spacesuit_provider_docker::radio_system::CONTROLLER_LAUNCH_PROGRESS_PREFIX,
                &observer,
            );
            records.feed(&serde_json::to_vec(&invalid).unwrap(), &observer);
            records.feed(b"\n", &observer);
        }
        records.feed(&vec![b'x'; 4096], &observer);
        assert!(records.line.len() <= 256);
        records.feed(
            b"spacesuit-launch-progress null\nspacesuit-launch-progress null\n",
            &observer,
        );
        assert_eq!(
            *samples.lock().unwrap(),
            [
                Some(LaunchProgressEvent::Stage(LaunchStage::CloningRepository)),
                Some(clone),
                None
            ]
        );
    }

    #[test]
    fn clone_progress_opt_in_defaults_to_legacy_for_launch_and_query() {
        let registered: ControllerAdminRequest = serde_json::from_value(serde_json::json!({
            "kind": "launch-registered", "project_id": "project-1",
            "environment_instance": "default", "idempotency_key": "launch-1",
            "desktop_public_key": null,
        }))
        .unwrap();
        assert!(matches!(
            registered,
            ControllerAdminRequest::LaunchRegistered {
                observe_progress: false,
                wait_for_services: true,
                ..
            }
        ));
        for observe in [false, true] {
            let query: ControllerAdminRequest = serde_json::from_value(serde_json::json!({
                "kind": "query-launch", "idempotency_key": "launch-1", "observeProgress": observe,
            }))
            .unwrap();
            assert!(
                matches!(query, ControllerAdminRequest::QueryLaunch { observe_progress, .. } if observe_progress == observe)
            );
        }
        let query: ControllerAdminRequest = serde_json::from_value(serde_json::json!({
            "kind": "query-launch", "idempotency_key": "launch-1",
        }))
        .unwrap();
        assert!(matches!(
            query,
            ControllerAdminRequest::QueryLaunch {
                observe_progress: false,
                ..
            }
        ));
    }

    fn process_outcome(
        termination: SupervisedTermination,
        exit_code: u32,
        stdout: Vec<u8>,
    ) -> SupervisedProcessOutcome {
        SupervisedProcessOutcome {
            termination,
            process: NativeProcessTermination::Exit { exit_code },
            retained_bytes: stdout.len() as u64,
            buffer_high_water_bytes: stdout.len() as u64,
            stdout,
            stderr: Vec::new(),
        }
    }
    #[test]
    fn private_input_comparison_uses_ordinary_frame_bound() {
        use spacesuit_core::{
            configuration::Digest, environment::EnvironmentInstanceId, host_control::Id,
            projections::SecretBytes,
        };

        let request = ControllerAdminRequest::ComparePreparedInputs {
            runtime_id: Id::new("runtime").unwrap(),
            project_id: Id::new("project").unwrap(),
            environment_instance: EnvironmentInstanceId::default(),
            identity: crate::DevContainerAttachIdentity::from_label_values(
                "/projects/compare".to_owned(),
                "/projects/compare/.devcontainer/devcontainer.json".to_owned(),
            )
            .unwrap(),
            auto_update: true,
            desktop_public_key: None,
            prepared_input_reference: None,
            nonsecret_input_fingerprint: Digest::of_text("comparison selection"),
            private_input_digest: SecretBytes::new(vec![0; 32]).unwrap(),
        };
        let body = super::encode_controller_admin(&request).unwrap();
        assert!(body.len() <= MAX_RUNTIME_CONTROLLER_FRAME_BYTES);
        let decoded: ControllerAdminRequest =
            spacesuit_core::runtime_control::read_bounded_runtime_controller_json(body.as_slice())
                .unwrap();
        assert_eq!(
            serde_json::to_value(decoded).unwrap(),
            serde_json::to_value(request).unwrap()
        );
    }

    #[test]
    fn open_exec_selections_and_empty_results_are_closed_private_frames() {
        use crate::ExecInputSelection;
        use spacesuit_core::{
            configuration::Digest, environment::EnvironmentInstanceId, host_control::Id,
            projections::SecretBytes,
        };
        let identity = crate::DevContainerAttachIdentity::from_label_values(
            "/projects/exec".to_owned(),
            "/projects/exec/.devcontainer/devcontainer.json".to_owned(),
        )
        .unwrap();
        for selection in [
            ExecInputSelection::CurrentInputs {
                identity: identity.clone(),
                auto_update: true,
                nonsecret_input_fingerprint: Digest::of_text("captured inputs"),
                private_input_digest: SecretBytes::new(vec![1; 32]).unwrap(),
            },
            ExecInputSelection::Saved {},
            ExecInputSelection::Applied {
                identity: Some(identity),
            },
            ExecInputSelection::Applied { identity: None },
        ] {
            let request = ControllerAdminRequest::OpenExec {
                runtime_id: Id::new("runtime").unwrap(),
                project_id: Id::new("project").unwrap(),
                environment_instance: EnvironmentInstanceId::default(),
                desktop_public_key: None,
                selection,
            };
            let body = super::encode_controller_admin(&request).unwrap();
            assert!(body.len() <= MAX_RUNTIME_CONTROLLER_FRAME_BYTES);
            let decoded: ControllerAdminRequest =
                spacesuit_core::runtime_control::read_bounded_runtime_controller_json(
                    body.as_slice(),
                )
                .unwrap();
            let value = serde_json::to_value(&request).unwrap();
            assert_eq!(serde_json::to_value(decoded).unwrap(), value);
            assert_eq!(value["kind"], "open-exec");
            assert_eq!(value["runtimeId"], "runtime");
            for scope in ["request", "selection"] {
                let mut invalid = value.clone();
                let fields = if scope == "request" {
                    &mut invalid
                } else {
                    &mut invalid["selection"]
                };
                fields["unexpected"] = serde_json::json!(true);
                assert!(
                    serde_json::from_value::<ControllerAdminRequest>(invalid).is_err(),
                    "{scope}"
                );
            }
            let mut invalid = value;
            invalid["selection"]["kind"] = serde_json::json!("unknown-selection");
            assert!(serde_json::from_value::<ControllerAdminRequest>(invalid).is_err());
        }
        for value in [
            serde_json::json!({"kind":"configuration-mismatch"}),
            serde_json::json!({"kind":"not-ready", "preparedInputReference":null}),
        ] {
            let response: ControllerAdminResponse = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(response).unwrap(), value);
            let mut invalid = value;
            invalid["unexpected"] = serde_json::json!(true);
            assert!(serde_json::from_value::<ControllerAdminResponse>(invalid).is_err());
        }
    }

    #[test]
    fn private_maintenance_transports_captured_files() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use spacesuit_core::{
            configuration::Digest, runtime_control::RUNTIME_CONTROLLER_CONTRACT_VERSION,
        };

        let content = vec![b'x'; 2 * 1024 * 1024];
        let encoded = STANDARD.encode(&content);
        let digest = Digest::of_bytes(&content);
        let file = serde_json::json!({
            "projectionId": "selected-file", "targetClaimIdDigest": digest,
            "targetPath": "/workspace/generated.txt", "permissions": 384,
            "sourceVersion": "auth-source-00000000000000000000000000000000",
            "integrityDigest": digest, "content": encoded,
        });
        let authentication = serde_json::json!({
            "projectionId": "selected-auth", "targetClaimIdDigest": digest,
            "targetPath": "/home/developer/.codex/auth.json", "planFingerprint": digest,
            "sourceVersion": "auth-source-00000000000000000000000000000000",
            "priorSourceVersion": null, "integrityDigest": digest, "secret": encoded,
        });
        for operation in ["sync-generated", "refresh-authentication"] {
            let request = serde_json::json!({
                "contractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
                "operation": operation, "runtimeId": "runtime", "projectId": "project",
                "environmentId": "environment", "registrationGeneration": 1,
                "expectedEnvironmentGeneration": 1, "idempotencyKey": "maintenance",
            });
            let value = if operation == "sync-generated" {
                serde_json::json!({"kind":operation, "request":request,
                    "configuration_digest":digest, "files":[file]})
            } else {
                serde_json::json!({"kind":operation, "request":request,
                    "authentication":authentication})
            };
            let request: ControllerAdminRequest = serde_json::from_value(value).unwrap();
            let body = super::encode_controller_admin(&request).unwrap();
            let decoded: ControllerAdminRequest =
                spacesuit_core::runtime_control::read_bounded_runtime_controller_admin_json(
                    body.as_slice(),
                )
                .unwrap();
            assert_eq!(
                serde_json::to_value(decoded).unwrap(),
                serde_json::to_value(request).unwrap()
            );
        }
    }

    #[test]
    fn controller_admin_accepts_successful_environment_release() {
        accepts_successful_environment_release::<spacesuit_provider_docker::DockerResourceSet>();
        accepts_successful_environment_release::<
            spacesuit_provider_kubernetes::KubernetesResourceSet,
        >();
    }

    fn accepts_successful_environment_release<R: RuntimeResources>() {
        let body = br#"{"kind":"released","runtime_id":"local-runtime","project_id":"project-1","environment_id":"environment-1","environment_generation":1}"#;
        let response = decode_controller_admin_response::<R>(process_outcome(
            SupervisedTermination::Natural,
            0,
            body.to_vec(),
        ))
        .unwrap();
        let crate::ControllerAdminResponse::Released {
            runtime_id,
            project_id,
            environment_id,
            environment_generation,
        } = response
        else {
            panic!("expected the exact environment release response");
        };
        assert_eq!(runtime_id.as_str(), "local-runtime");
        assert_eq!(project_id.as_str(), "project-1");
        assert_eq!(environment_id.as_str(), "environment-1");
        assert_eq!(environment_generation, 1);

        for (termination, exit_code) in [
            (SupervisedTermination::Natural, 1),
            (SupervisedTermination::TimedOut, 0),
        ] {
            assert!(
                decode_controller_admin_response::<R>(process_outcome(
                    termination,
                    exit_code,
                    body.to_vec(),
                ))
                .is_err()
            );
        }
    }

    #[test]
    fn project_name_conflict_reaches_the_native_user_without_private_paths() {
        project_name_conflict::<spacesuit_provider_docker::DockerResourceSet>();
        project_name_conflict::<spacesuit_provider_kubernetes::KubernetesResourceSet>();
    }

    fn project_name_conflict<R: RuntimeResources>() {
        let body = serde_json::to_vec(&ControllerAdminResponse::ProjectNameConflict).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({"kind":"project-name-conflict"})
        );
        let error = decode_controller_admin_response::<R>(process_outcome(
            SupervisedTermination::Natural,
            1,
            body.clone(),
        ))
        .unwrap_err();
        assert_eq!(
            error.code,
            spacesuit_core::host_control::HostControlErrorCode::Conflict
        );
        assert_eq!(
            error.message,
            "Project name is already registered to another project root; choose a different project.name."
        );
        assert!(!error.retryable);
        assert!(
            decode_controller_admin_response::<R>(process_outcome(
                SupervisedTermination::Natural,
                0,
                body
            ))
            .is_err()
        );
    }

    #[test]
    fn controller_admin_requires_failure_output_to_match_process_failure() {
        failure_output_matches_process_failure::<spacesuit_provider_docker::DockerResourceSet>();
        failure_output_matches_process_failure::<
            spacesuit_provider_kubernetes::KubernetesResourceSet,
        >();
    }

    fn failure_output_matches_process_failure<R: RuntimeResources>() {
        let body = serde_json::to_vec(&ControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid,
        })
        .unwrap();
        assert!(matches!(
            decode_controller_admin_response::<R>(process_outcome(
                SupervisedTermination::Natural,
                1,
                body.clone(),
            ))
            .unwrap(),
            crate::ControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            }
        ));
        assert!(
            decode_controller_admin_response::<R>(process_outcome(
                SupervisedTermination::Natural,
                0,
                body,
            ))
            .is_err()
        );
    }
}
