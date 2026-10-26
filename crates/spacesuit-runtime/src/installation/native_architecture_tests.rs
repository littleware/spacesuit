//! TC-ACC-BACKEND-KUBERNETES-002 / K01, K04, K07, K15, K27, K32.
//! Uses the approved private-pin setup path and real Controller operations.
//! No public-registry, real-client chat, or complete G12 claim is made here.
use super::*;
use crate::{ControllerAdminRequest, ControllerAdminResponse, ControllerAdministration};
use spacesuit_core::{
    backend::{
        CapturedExecRequest, RuntimeEffect, RuntimeProvider, RuntimeResources, effect_failure,
        normalize_ed25519_public_key,
    },
    configuration::ConfigurationDocument,
    environment::EnvironmentInstanceId,
    runtime_control::{
        FreshOutcome, RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerControlRequest,
        RuntimeControllerControlResponse, RuntimeControllerOperation, RuntimeControllerOutcome,
        RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    },
};
use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;
use std::{
    error::Error,
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn exercise(
    root: &Path,
    store: &OperationsStore,
    name: &Id,
    architecture: TargetArchitecture,
) -> Result<(), Box<dyn Error>> {
    let pin = |key| ImagePin::new(std::env::var(key).expect("explicit native image pin"));
    let controller = pin("SPACESUIT_K8S_TEST_CONTROLLER_IMAGE")?;
    let engine = pin("SPACESUIT_K8S_TEST_ENGINE_IMAGE")?;
    let image = pin("SPACESUIT_K8S_TEST_IMAGE")?;
    let context = std::env::var("SPACESUIT_K8S_TEST_CONTEXT")?;
    assert!(context.starts_with("k3d-spacesuit-native-"));
    let installation = add_with_image_resolver(
        store,
        RuntimeAdd {
            name: name.clone(),
            kubeconfig: PathBuf::from(std::env::var("SPACESUIT_K8S_TEST_KUBECONFIG")?),
            context: Some(context),
            radio: false,
            controller_image: controller.as_str().into(),
            engine_image: engine.as_str().into(),
            hub_image: controller.as_str().into(),
            qualification_image: image.as_str().into(),
        },
        |phase| eprintln!("native architecture setup: {phase:?}"),
        |reference, selected| {
            assert_eq!(selected, architecture);
            ImagePin::new(reference).map_err(Into::into)
        },
    )?;
    let deployment = installation.deployment()?;
    assert_eq!(deployment.architecture, Some(architecture));
    let runtime = store
        .read_runtime::<KubernetesTarget>(name)?
        .expect("saved runtime");
    let key = normalize_ed25519_public_key(&fs::read(root.join("id_ed25519.pub"))?)
        .ok_or("native fixture SSH public key is invalid")?;
    for (mode, network) in [("normal", "default-allow"), ("strong", "default-deny")] {
        let project_root = root.join(mode);
        fs::create_dir_all(project_root.join(".devcontainer"))?;
        fs::write(
            project_root.join(".devcontainer/spacesuit.compose.yaml"),
            format!("services:\n  spacesuit:\n    image: {}\n", image.as_str()),
        )?;
        let auth = project_root.join("auth.json");
        fs::write(
            &auth,
            br#"{"auth_mode":"apikey","OPENAI_API_KEY":"synthetic-native-test"}"#,
        )?;
        let project_id = Id::new(format!("native-{mode}"))?;
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&serde_json::json!({
                "schema_version":"1", "project":{"name":project_id},
                "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny"}},
                "storage":{"workspace":"container","codex_home":"container"},
                "network":{"mode":network}, "radio":{"enabled":false},
                "agents":{"codex":{"auto_update":false}},
                "authentication":{"codex":{"file":auth,"mode":"copy"}}
            }))?)?;
        let (project, system) =
            crate::native_kubernetes::prepare_project_with_image_resolver::<Box<dyn Error>>(
                &project_root,
                configuration,
                &runtime,
                false,
                |reference, selected| {
                    assert_eq!(selected, architecture);
                    ImagePin::new(reference).map_err(Into::into)
                },
            )?;
        let plan = project.plan.clone();
        assert!(matches!(
            system.controller_admin(&ControllerAdminRequest::RegisterProject {
                project: Box::new(project),
            })?,
            ControllerAdminResponse::ProjectRegistered { .. }
        ));
        let launch_key = unique_id("native-launch")?;
        let mut response = system.controller_admin(&ControllerAdminRequest::LaunchRegistered {
            observe_progress: false,
            wait_for_services: true,
            project_id: project_id.clone(),
            environment_instance: EnvironmentInstanceId::new("default")?,
            idempotency_key: launch_key.clone(),
            desktop_public_key: Some(key.clone()),
            prepared_input_reference: None,
        })?;
        let deadline = Instant::now() + Duration::from_secs(180);
        let connection = loop {
            match response {
                ControllerAdminResponse::Launch {
                    connection: Some(connection),
                    ..
                }
                | ControllerAdminResponse::EnvironmentConnection { connection } => {
                    break connection;
                }
                ControllerAdminResponse::Launch {
                    receipt,
                    connection: None,
                } if receipt.outcome == FreshOutcome::Pending && Instant::now() < deadline => {}
                ControllerAdminResponse::Launch { receipt, .. } => {
                    return Err(format!(
                        "native launch ended with {:?}: {:?}, {:?}",
                        receipt.outcome, receipt.error_code, receipt.diagnostic
                    )
                    .into());
                }
                ControllerAdminResponse::Failed { failure } => {
                    return Err(format!("native launch was refused: {failure:?}").into());
                }
                _ => return Err("native launch returned an unrelated response".into()),
            }
            thread::sleep(Duration::from_millis(250));
            response = system.controller_admin(&ControllerAdminRequest::QueryLaunch {
                observe_progress: false,
                idempotency_key: launch_key.clone(),
            })?;
        };
        assert_eq!(connection.runtime.architecture, architecture);
        let original_primary = connection.resources.primary_ownership().resource_id.clone();
        let original_boot = connection
            .resources
            .compute_instance_id()
            .cloned()
            .ok_or("native launch has no compute identity")?;
        let mut provider =
            KubernetesRuntimeProvider::new(system.client().clone(), deployment.clone())?;
        let machine = match architecture {
            TargetArchitecture::Arm64 => "aarch64",
            TargetArchitecture::Amd64 => "x86_64",
        };
        let command = format!(
            "test \"$(uname -m)\" = {machine}; codex --version; printf 'echo $((20 + 22))\\n' > /workspace/native-sum.sh; test \"$(bash /workspace/native-sum.sh)\" = 42; printf protected > /home/developer/native-sandbox-canary; codex sandbox -C /workspace -P :workspace -- /bin/sh -ec 'test \"$(sh /workspace/native-sum.sh)\" = 42; printf allowed > /workspace/native-sandbox-canary; if printf forbidden > /home/developer/native-sandbox-canary; then exit 9; fi'; test \"$(cat /home/developer/native-sandbox-canary)\" = protected"
        );
        let operation = unique_id("native-exec")?;
        let result = provider
            .exec(
                &RuntimeEffect::new(&operation, "exec", &plan)?,
                CapturedExecRequest::new(
                    connection.resources.clone(),
                    vec!["/bin/bash".into(), "-ec".into(), command],
                )?,
            )
            .map_err(effect_failure)?
            .payload
            .ok_or("native exec returned no result")?;
        assert_eq!(
            result.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        eprintln!("native {mode}: registration, useful work and workspace sandbox passed");
        for (operation, expected) in [
            (
                RuntimeControllerOperation::StopEnvironment,
                RuntimeControllerOutcome::StoppedRetained,
            ),
            (
                RuntimeControllerOperation::StartEnvironment,
                RuntimeControllerOutcome::Started,
            ),
        ] {
            let ControllerAdminResponse::Inventory { environments, .. } =
                system.controller_admin(&ControllerAdminRequest::Inventory)?
            else {
                return Err("native inventory unavailable".into());
            };
            let selected = environments
                .into_iter()
                .find(|entry| entry.environment.project_id == project_id)
                .ok_or("native environment missing from inventory")?
                .environment;
            let request = RuntimeControllerRequest {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
                operation,
                runtime_id: runtime.runtime_id.clone(),
                project_id: Some(project_id.clone()),
                environment_id: selected.environment_id,
                profile_generation: Some(selected.profile_generation),
                expected_environment_generation: Some(selected.environment_generation),
                creation_idempotency_key: None,
                idempotency_key: unique_id("native-lifecycle")?,
                retain_state: (operation == RuntimeControllerOperation::StopEnvironment)
                    .then_some(true),
            };
            request.validate().expect("valid native lifecycle fixture");
            let response =
                system.controller_request(&RuntimeControllerControlRequest::Runtime {
                    request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
                })?;
            let receipt = match response {
                RuntimeControllerControlResponse::Runtime { receipt } => receipt,
                RuntimeControllerControlResponse::Failed { failure } => {
                    return Err(format!("native lifecycle refused: {failure:?}").into());
                }
                _ => return Err("native lifecycle returned an unrelated response".into()),
            };
            let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
                return Err("native lifecycle returned an unrelated receipt".into());
            };
            receipt
                .validate_for_request(&request)
                .expect("matching lifecycle receipt");
            assert_eq!(receipt.outcome, expected);
        }
        let ControllerAdminResponse::EnvironmentConnection {
            connection: restarted,
        } = system.controller_admin(&ControllerAdminRequest::EnvironmentConnection {
            project_id: project_id.clone(),
            environment_id: connection.resources.environment_id().clone(),
        })?
        else {
            return Err("native restart did not restore a connection".into());
        };
        assert_eq!(restarted.runtime.architecture, architecture);
        assert_eq!(
            restarted.resources.primary_ownership().resource_id,
            original_primary
        );
        assert!(restarted.resources.compute_instance_id().is_some());
        assert_ne!(
            restarted.resources.compute_instance_id(),
            Some(&original_boot)
        );
        let operation = unique_id("native-retained-exec")?;
        let result = provider.exec(&RuntimeEffect::new(&operation, "exec", &plan)?,
            CapturedExecRequest::new(restarted.resources, vec!["/bin/bash".into(), "-ec".into(),
                format!("test \"$(uname -m)\" = {machine}; test \"$(bash /workspace/native-sum.sh)\" = 42; codex --version")])?)
            .map_err(effect_failure)?.payload.ok_or("native exec returned no result")?;
        assert_eq!(result.exit_code, Some(0));
        eprintln!("native {mode}: registration, useful work and retained restart passed");
    }
    Ok(())
}

#[test]
#[ignore = "requires an owned native three-node k3d fixture, loaded exact image pins and a private test directory"]
fn native_kubernetes_registration_work_restart_and_removal() {
    let root = fs::canonicalize(
        std::env::var_os("SPACESUIT_K8S_TEST_ROOT").expect("explicit fixture root"),
    )
    .unwrap();
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("spacesuit-native-")
    );
    let architecture = match std::env::var("SPACESUIT_K8S_TEST_ARCHITECTURE")
        .unwrap()
        .as_str()
    {
        "arm64" => TargetArchitecture::Arm64,
        "amd64" => TargetArchitecture::Amd64,
        _ => panic!("unsupported test architecture"),
    };
    let store = OperationsStore::open(root.join("operations")).unwrap();
    let name = Id::new("native-architecture").unwrap();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        exercise(&root, &store, &name, architecture)
    }));
    if let Ok(Err(error)) = &outcome {
        eprintln!("native architecture failure: {error}");
    }
    // Use the product's exact-UID uninstall even when an assertion fails.
    let cleanup = if load(&store, &name).unwrap().is_some() {
        preview_removal(&store, &name, false).and_then(|preview| {
            remove(&store, &preview, |stage| {
                eprintln!("native architecture removal: {stage:?}");
                Ok(())
            })
        })
    } else {
        Ok(())
    };
    assert!(
        cleanup.is_ok(),
        "owned native runtime cleanup failed: {cleanup:?}"
    );
    assert!(load(&store, &name).unwrap().is_none());
    outcome
        .expect("native architecture assertion failed")
        .unwrap();
}
