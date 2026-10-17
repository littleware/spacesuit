//! Shared bounded administration protocol for runtime installations.
use crate::{ControllerAdminRequest, ControllerAdminResponse};
use spacesuit_core::{
    backend::RuntimeResources,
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
        let connection = runtime.target.connection().ok_or_else(|| {
            HostControlError::invalid("selected runtime has no connection on this machine")
        })?;
        let client = spacesuit_provider_kubernetes::KubernetesClient::connect(connection)?;
        let deployment = client.read_deployment(runtime.target.system_namespace())?;
        let target = spacesuit_provider_kubernetes::KubernetesTarget::new(&deployment, None)?;
        if deployment.runtime_id != runtime.runtime_id
            || target.fingerprint() != runtime.target.fingerprint()
        {
            return Err(HostControlError::invalid(
                "selected runtime installation identity has changed",
            ));
        }
        client.check_installation(&deployment)?;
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
        self.client.start_controller(&self.deployment)?;
        self.wait_service(spacesuit_provider_kubernetes::KubernetesClient::controller_status)?;
        match self.controller_admin(&ControllerAdminRequest::QueryInstallationQuota)? {
            ControllerAdminResponse::InstallationQuota { .. } => Ok(()),
            _ => Err(HostControlError::backend_failure(false)),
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
            self.client
                .exchange_controller_request(&self.deployment, body, cancellation)?
        };
        if result.stdout.is_empty() || result.stdout.len() > MAX_RUNTIME_CONTROLLER_FRAME_BYTES {
            return Err(HostControlError::partial_state());
        }
        let response: RuntimeControllerControlResponse = serde_json::from_slice(&result.stdout)
            .map_err(|_| HostControlError::partial_state())?;
        let failed = matches!(response, RuntimeControllerControlResponse::Failed { .. });
        if result.exit_code.is_none() || failed == (result.exit_code == Some(0)) {
            return Err(HostControlError::partial_state());
        }
        Ok(response)
    }
}

impl ControllerAdministration for KubernetesControllerAdministration {
    type ResourceSet = spacesuit_provider_kubernetes::KubernetesResourceSet;
    fn controller_request(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        if matches!(request, RuntimeControllerControlRequest::Runtime { .. }) {
            self.ensure_controller()?;
        }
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
        if !matches!(
            request,
            ControllerAdminRequest::CodexUpdateStatus { .. }
                | ControllerAdminRequest::Inventory
                | ControllerAdminRequest::ExportSource { .. }
                | ControllerAdminRequest::InspectPolicy { .. }
                | ControllerAdminRequest::InspectEnvironment { .. }
                | ControllerAdminRequest::PreviewRemoval { .. }
                | ControllerAdminRequest::QueryLaunch { .. }
                | ControllerAdminRequest::EnvironmentConnection { .. }
                | ControllerAdminRequest::CheckProjectName { .. }
                | ControllerAdminRequest::ListProjects
                | ControllerAdminRequest::QueryInstallationQuota
        ) {
            self.ensure_controller()?;
        }
        decode_controller_admin_response(
            self.exchange_administration(encode_controller_admin(request)?, false)?,
        )
    }

    fn exchange_administration(
        &self,
        body: Zeroizing<Vec<u8>>,
        one_shot: bool,
    ) -> Result<SupervisedProcessOutcome, HostControlError> {
        let cancellation = spacesuit_core::process::CancellationToken::default();
        let result = if one_shot {
            self.client
                .exchange_controller_admin_once(&self.deployment, body, cancellation)?
        } else {
            self.client
                .exchange_controller_admin(&self.deployment, body, cancellation)?
        };
        // Missing or invalid process status leaves the mutation uncertain even
        // if its output happens to parse as a successful Controller response.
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
