//! Shared bounded administration protocol for runtime installations.
use crate::{ControllerAdminRequest, ControllerAdminResponse};
use spacesuit_core::{
    backend::RuntimeResources,
    host_control::HostControlError,
    process::{NativeProcessTermination, SupervisedProcessOutcome, SupervisedTermination},
    runtime_control::MAX_RUNTIME_CONTROLLER_FRAME_BYTES,
};
use zeroize::Zeroizing;

pub trait ControllerAdministration {
    type ResourceSet: RuntimeResources;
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
    fn exchange_administration(
        &self,
        body: Zeroizing<Vec<u8>>,
        one_shot: bool,
    ) -> Result<SupervisedProcessOutcome, HostControlError> {
        self.exchange_controller_admin(body, one_shot)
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
        let body = br#"{"kind":"released","runtime_id":"local-runtime","project_id":"project-1","environment_id":"environment-1","environment_generation":1}"#;
        let response =
            decode_controller_admin_response::<spacesuit_provider_docker::DockerResourceSet>(
                process_outcome(SupervisedTermination::Natural, 0, body.to_vec()),
            )
            .unwrap();
        let ControllerAdminResponse::Released {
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
                decode_controller_admin_response::<spacesuit_provider_docker::DockerResourceSet>(
                    process_outcome(termination, exit_code, body.to_vec(),)
                )
                .is_err()
            );
        }
    }

    #[test]
    fn project_name_conflict_reaches_the_native_user_without_private_paths() {
        let body = serde_json::to_vec(&ControllerAdminResponse::ProjectNameConflict).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({"kind":"project-name-conflict"})
        );
        let error =
            decode_controller_admin_response::<spacesuit_provider_docker::DockerResourceSet>(
                process_outcome(SupervisedTermination::Natural, 1, body.clone()),
            )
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
            decode_controller_admin_response::<spacesuit_provider_docker::DockerResourceSet>(
                process_outcome(SupervisedTermination::Natural, 0, body)
            )
            .is_err()
        );
    }

    #[test]
    fn controller_admin_requires_failure_output_to_match_process_failure() {
        let body = serde_json::to_vec(&ControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid,
        })
        .unwrap();
        assert!(matches!(
            decode_controller_admin_response::<spacesuit_provider_docker::DockerResourceSet>(
                process_outcome(SupervisedTermination::Natural, 1, body.clone(),)
            )
            .unwrap(),
            ControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            }
        ));
        assert!(
            decode_controller_admin_response::<spacesuit_provider_docker::DockerResourceSet>(
                process_outcome(SupervisedTermination::Natural, 0, body,)
            )
            .is_err()
        );
    }
}
