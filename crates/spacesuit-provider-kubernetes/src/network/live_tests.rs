//! TC-CON-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001: bounded K01/K35 subcheck.
//! Full runtime-add, useful-work and open-stream acceptance remain separate.
mod authority;
mod control;
mod inputs;
mod maintenance;
mod nodes;
mod packages;
mod renewal;
mod reply_loss;
mod resource_bounds;
mod workspace;
use super::*;
use crate::{Deployment, ImagePin, KubernetesClient, NamespaceBinding, ObjectName, PodSelection};
use k8s_openapi::api::core::v1::{Namespace, Pod};
use kube::{
    Api,
    api::{DeleteParams, PostParams, Preconditions},
};
use serde_json::json;
use spacesuit_core::{
    backend::RuntimeConnection as _,
    configuration::Digest,
    host_control::Id,
    network_control::{IpAddress, NetworkId, NetworkPlan},
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use std::{
    io::{Read, Write},
    path::Path,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Cleanup {
    client: KubernetesClient,
    namespaces: Vec<NamespaceBinding>,
}
impl Cleanup {
    fn request_removal(&self) {
        let api: Api<Namespace> = Api::all(self.client.api.clone());
        for namespace in &self.namespaces {
            let params = DeleteParams {
                preconditions: Some(Preconditions {
                    uid: Some(namespace.uid.as_str().into()),
                    resource_version: None,
                }),
                ..Default::default()
            };
            if self
                .client
                .call(
                    "remove exact test Namespace",
                    true,
                    api.delete(namespace.name.as_str(), &params),
                )
                .is_err()
            {
                eprintln!("exact engine-test namespace cleanup is incomplete");
            }
        }
    }

    fn finish(mut self) {
        self.request_removal();
        let api: Api<Namespace> = Api::all(self.client.api.clone());
        let deadline = Instant::now() + Duration::from_secs(120);
        for namespace in &self.namespaces {
            loop {
                let current = self
                    .client
                    .call(
                        "confirm exact test Namespace removal",
                        false,
                        api.get_opt(namespace.name.as_str()),
                    )
                    .unwrap();
                let Some(current) = current else { break };
                assert_eq!(
                    current.metadata.uid.as_deref(),
                    Some(namespace.uid.as_str()),
                    "test Namespace was replaced during cleanup"
                );
                assert!(
                    Instant::now() < deadline,
                    "test Namespace removal remains pending"
                );
                thread::sleep(Duration::from_millis(200));
            }
        }
        self.namespaces.clear();
    }

    fn finish_with_storage(self, deployment: &Deployment) {
        let client = self.client.clone();
        self.finish();
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            match client.retire_storage_configuration(deployment) {
                Ok(()) => break,
                Err(error)
                    if error.reason == crate::KubernetesReason::StorageUnavailable
                        && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(200))
                }
                Err(error) => panic!("environment-check cleanup failed: {error}"),
            }
        }
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        self.request_removal();
    }
}

fn command(arguments: &[&str]) -> String {
    private_command(
        "node witness",
        arguments,
        zeroize::Zeroizing::new(Vec::new()),
    )
    .to_string()
}

fn fixture_image_layout(image: &str) -> spacesuit_core::backend::ImageRootLayout {
    let output = command(&[
        "--context", &std::env::var("SPACESUIT_K8S_DOCKER_CONTEXT").unwrap(),
        "run", "--rm", "--network=none", "--user=1000:1000", "--read-only",
        "--cap-drop=ALL", "--security-opt=no-new-privileges", "--entrypoint=/usr/bin/find",
        image, "/", "-mindepth", "1", "-maxdepth", "1", "-type", "d", "-printf", "%f\\0",
    ]);
    assert!(output.ends_with('\0'));
    spacesuit_core::backend::ImageRootLayout::from_image_directories(
        spacesuit_core::backend::ContainerImage::new(image).unwrap(),
        output.trim_end_matches('\0').split('\0').map(String::from).collect(),
    ).unwrap()
}

fn private_command(
    stage: &str,
    arguments: &[&str],
    input: zeroize::Zeroizing<Vec<u8>>,
) -> zeroize::Zeroizing<String> {
    fixture_command("docker", stage, arguments, input, Duration::from_secs(30))
}

fn fixture_command(
    program: &str,
    stage: &str,
    arguments: &[&str],
    input: zeroize::Zeroizing<Vec<u8>>,
    timeout: Duration,
) -> zeroize::Zeroizing<String> {
    let mut command = NativeCommand::new(program)
        .unwrap()
        .args(arguments.iter().copied());
    for key in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "USERPROFILE",
        "HOME",
        "TEMP",
        "TMP",
        "TMPDIR",
        "LOCALAPPDATA",
        "APPDATA",
        "DOCKER_CONFIG",
        "DOCKER_CONTEXT",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command = command.env(key, value);
        }
    }
    let output = command
        .run_supervised_secret(
            input,
            SupervisionLimits::new(4 * 1024 * 1024, 4 * 1024 * 1024, timeout).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(
        output.termination,
        SupervisedTermination::Natural,
        "node fixture command timed out: {stage}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = if stderr.contains("Permission denied") {
        "permission denied"
    } else if stderr.contains("No such file or directory") {
        "file absent"
    } else {
        "command rejected"
    };
    assert_eq!(
        output.process,
        NativeProcessTermination::Exit { exit_code: 0 },
        "node fixture command failed: {stage}: {detail}"
    );
    zeroize::Zeroizing::new(
        String::from_utf8(output.stdout)
            .unwrap_or_else(|_| panic!("node fixture output was not UTF-8")),
    )
}

fn node_nft(
    deployment: &Deployment,
    engine: &PodSelection,
    node: &str,
    facts: &PrimaryNetworkFacts,
    arguments: &[&str],
) -> String {
    node_nft_input(deployment, engine, node, facts, arguments, Vec::new())
}

fn node_nft_input(
    deployment: &Deployment,
    engine: &PodSelection,
    node: &str,
    facts: &PrimaryNetworkFacts,
    arguments: &[&str],
    input: Vec<u8>,
) -> String {
    let context = std::env::var("SPACESUIT_K8S_DOCKER_CONTEXT")
        .expect("explicit engine qualification setting");
    assert!(node.starts_with(&format!(
        "k3d-{}-",
        std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
    )));
    let container = engine.container_id.strip_prefix("containerd://").unwrap();
    let tasks = command(&[
        "--context",
        &context,
        "exec",
        node,
        "ctr",
        "-n",
        "k8s.io",
        "tasks",
        "list",
    ]);
    let pid = tasks
        .lines()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            (fields.next() == Some(container))
                .then(|| fields.next().unwrap().parse::<u32>().unwrap())
        })
        .unwrap();
    // Directory entries describe the mountpoint. Stat the mounted namespace
    // itself to compare the kernel identity observed by the supervisor.
    let mounts = command(&[
        "--context",
        &context,
        "exec",
        node,
        "find",
        &deployment.network_engine.namespace_directory,
        "-mindepth",
        "1",
        "-maxdepth",
        "1",
        "-exec",
        "stat",
        "-Lc",
        "%d %i %n",
        "{}",
        ";",
    ]);
    let device = facts.namespace_device.to_string();
    let inode = facts.namespace_inode.to_string();
    let paths = mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, ' ');
            (fields.next() == Some(device.as_str()) && fields.next() == Some(inode.as_str()))
                .then(|| fields.next().unwrap())
        })
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 1, "fault target must be unambiguous");
    assert!(paths[0].starts_with(&format!(
        "{}/",
        deployment.network_engine.namespace_directory
    )));
    let namespace = format!("--net={}", paths[0]);
    let loader_name = match deployment.architecture() {
        spacesuit_core::operations::TargetArchitecture::Amd64 => "ld-linux-x86-64.so.2",
        spacesuit_core::operations::TargetArchitecture::Arm64 => "ld-linux-aarch64.so.1",
    };
    let loader = format!("/proc/{pid}/root/usr/lib/{loader_name}");
    let libraries = format!("/proc/{pid}/root/usr/lib");
    let nft = format!("/proc/{pid}/root/usr/bin/nft");
    let mut argv = vec![
        "--context",
        &context,
        "exec",
        "-i",
        node,
        "nsenter",
        &namespace,
        &loader,
        "--library-path",
        &libraries,
        &nft,
    ];
    argv.extend_from_slice(arguments);
    private_command("exact namespace nft", &argv, zeroize::Zeroizing::new(input)).to_string()
}

fn exec(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
    argv: &[&str],
) -> (String, i32) {
    let mut channel = client
        .exec_stream(
            deployment,
            selected,
            &argv.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>(),
            false,
            false,
        )
        .unwrap();
    channel
        .set_deadline(Instant::now() + Duration::from_secs(30))
        .unwrap();
    let mut output = Vec::new();
    channel
        .take_stdout()
        .unwrap()
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut output)
        .unwrap();
    assert!(output.len() <= 4 * 1024 * 1024);
    let deadline = Instant::now() + Duration::from_secs(5);
    let code = loop {
        if let Some(exit) = channel.try_wait().unwrap() {
            break exit.exit_code.expect("known fixture exit");
        }
        assert!(Instant::now() < deadline, "fixture exit was not observed");
        thread::sleep(Duration::from_millis(10));
    };
    (String::from_utf8(output).unwrap(), code)
}

fn engine_request(
    client: &KubernetesClient,
    deployment: &Deployment,
    engine: &PodSelection,
    executable: &Digest,
    request: &NetworkEngineRequest,
) -> NetworkEngineResponse {
    client
        .network_engine_request(deployment, engine, executable, |hello| {
            let mut request = request.clone();
            request.engine = hello.engine.clone();
            if let Some(desired) = &mut request.desired {
                let NetworkPlan::BaselineIsolation(plan) = &desired.plan else {
                    panic!("baseline test")
                };
                desired.expected_program_digest = desired
                    .bindings
                    .compile_baseline(plan, &desired.target, &request.engine)
                    .unwrap()
                    .digest()
                    .clone();
            }
            Ok(request)
        })
        .unwrap()
}

fn inspect_primary(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
) -> Option<spacesuit_admission_supervisor::Inspection> {
    let output = client
        .exec_captured(
            deployment,
            selected,
            &[
                spacesuit_admission_supervisor::EXECUTABLE.into(),
                "inspect-primary".into(),
            ],
            zeroize::Zeroizing::new(Vec::new()),
            spacesuit_admission_supervisor::MAX_RESPONSE_BYTES,
            Duration::from_secs(8),
            CancellationToken::default(),
        )
        .ok()?;
    if output.exit_code != Some(0) {
        return None;
    }
    let observed: spacesuit_admission_supervisor::Inspection =
        serde_json::from_slice(&output.stdout).ok()?;
    client.check_pod(deployment, selected).ok()?;
    observed.complete.then_some(observed)
}

fn inspect_policy(
    client: &KubernetesClient,
    deployment: &Deployment,
    selected: &PodSelection,
) -> policy::PolicyObservation {
    let mut input = Vec::new();
    write_engine_frame(&mut input, &policy::PolicyRequest::Inspect).unwrap();
    let output = client
        .exec_captured(
            deployment,
            selected,
            &[
                policy::BINARY.into(),
                "policy-services".into(),
                "request".into(),
            ],
            zeroize::Zeroizing::new(input),
            MAX_ENGINE_FRAME_BYTES + 4,
            Duration::from_secs(8),
            CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(output.exit_code, Some(0));
    client.check_pod(deployment, selected).unwrap();
    read_engine_frame(output.stdout.as_slice()).unwrap()
}

fn installed_engine_fixture(
    prefix: &str,
) -> (KubernetesClient, crate::ClusterFacts, Deployment, Cleanup) {
    let setting = |key| std::env::var(key).expect("explicit engine qualification setting");
    let identity = format!(
        "{prefix}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis()
    );
    let runtime = Id::new(identity).unwrap();
    let connection = crate::RuntimeConnection::new(
        runtime.clone(),
        Path::new(&setting("SPACESUIT_K8S_TEST_KUBECONFIG")),
        setting("SPACESUIT_K8S_TEST_CONTEXT"),
    )
    .unwrap();
    let client = KubernetesClient::connect(&connection).unwrap();
    let facts = client.discover_cluster().unwrap();
    let namespaces = client.prepare_namespaces(&runtime, None).unwrap();
    let cleanup = Cleanup {
        client: client.clone(),
        namespaces: vec![
            namespaces.workload.clone(),
            namespaces.engine.clone(),
            namespaces.system.clone(),
        ],
    };
    let mut deployment: Deployment =
        serde_json::from_value(crate::test_support::deployment()).unwrap();
    deployment.architecture = Some(facts.architecture);
    deployment.runtime_id = runtime.clone();
    deployment.system_namespace = namespaces.system;
    deployment.workload_namespace = namespaces.workload;
    deployment.network_engine.namespace = namespaces.engine;
    deployment.images.controller =
        ImagePin::new(setting("SPACESUIT_K8S_CONTROLLER_IMAGE")).unwrap();
    deployment.network_engine.policy_image = deployment.images.controller.clone();
    deployment.network_engine.image = ImagePin::new(setting("SPACESUIT_K8S_ENGINE_IMAGE")).unwrap();
    deployment.network_engine.namespace_directory = "/var/run/netns".into();
    deployment.network = facts.network.clone();
    deployment.default_runtime.seccomp.profile_digest = facts.profile_digest.clone();
    deployment.storage.class_name = ObjectName::new(format!(
        "storage-{}",
        &Digest::of_text(runtime.as_str()).as_str()[7..39]
    ))
    .unwrap();
    deployment.validate().unwrap();
    client.install_authority(&deployment).unwrap();
    client
        .install_node_engine(&deployment, facts.profile.clone())
        .unwrap();
    (client, facts, deployment, cleanup)
}

fn compile_environment_plan(
    configuration: &spacesuit_core::configuration::ConfigurationDocument,
    discovery: &crate::KubernetesDiscovery,
    binding: &spacesuit_core::configuration::KubernetesProviderBinding,
) -> spacesuit_core::configuration::ResolvedPlan {
    use spacesuit_core::{
        backend::RuntimeDiscovery,
        configuration::{CompilationInputs, OperationalSelector, compile_resolved_plan},
    };
    let now = jiff::Timestamp::now();
    let expires = (now + Duration::from_secs(3600)).to_string();
    let backend = discovery
        .capabilities(configuration, &now.to_string(), &expires)
        .unwrap();
    let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
    let claims = spacesuit_core::projections::projection_target_claims(configuration).unwrap();
    compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            provider_binding: Some(binding),
            target_claims: &claims,
            reserved_target_claims: &[],
            observed_now: &now.to_string(),
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )
    .unwrap()
}

#[test]
#[ignore = "requires explicit local k3d, installed engine pins and both provider image pins"]
fn environment_seeds_once_admits_and_preserves_disk_across_retained_restart() {
    use spacesuit_core::{
        backend::{
            AppServerRequest, ContainerImage, DevContainerAttachIdentity, RuntimeEffect,
            RuntimeProvider, RuntimeResources, RuntimeWorkspaceRequest,
        },
        configuration::ConfigurationDocument,
        projections::PreparedProjectionSet,
    };
    let replacement_image =
        ImagePin::new(std::env::var("SPACESUIT_K8S_REPLACEMENT_IMAGE").unwrap()).unwrap();
    let (client, facts, mut deployment, mut cleanup) =
        installed_engine_fixture("environment-check");
    deployment.storage.environment_gib = 8;
    let image = ImagePin::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap()).unwrap();
    let mut nested_sandbox = ("unobserved".to_owned(), None, "BLOCKED reason=unobserved");
    let mut preserve_installation = false;
    let run = || -> Result<(), crate::KubernetesError> {
        client.prepare_storage(&deployment)?;
        deployment.default_runtime.qualification_digest = client.qualify_installation(
            &deployment,
            &facts,
            &image,
            &Id::new("qualify-provider-installation").unwrap(),
        )?;
        let project_configuration = json!({"schema_version":"1","project":{"name":"provider-storage-check"},"runtime":"qualification","workspace":{"mode":"local-only"},"container":{"engine":{"host":"deny","private":{"enabled":false}}},"network":{"mode":"default-allow"}});
        let configuration = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&project_configuration).unwrap(),
        )
        .unwrap()
        .with_kubernetes_backend(&deployment.backend_configuration()?)
        .unwrap();
        eprintln!("environment check: installation qualified");
        let discovery = client.discover_runtime(&deployment)?;
        let sources = crate::PreparedSourceBindings {
            schema_version: crate::PreparedSourceVersion::V1,
            runtime_id: deployment.runtime_id.clone(),
            workload_namespace_uid: deployment.workload_namespace.uid.clone(),
            bindings: Vec::new(),
        };
        let binding = discovery.plan_binding(&deployment, &sources)?;
        let compile_plan = |configuration: &ConfigurationDocument| {
            compile_environment_plan(configuration, &discovery, &binding)
        };
        let plan = compile_plan(&configuration);
        let request = RuntimeWorkspaceRequest {
            image_root_layout: (!configuration.network_control_enabled()).then(|| fixture_image_layout(image.as_str())),
            codex_egress: None,
            workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
            configuration,
            environment_instance: Default::default(),
            image: ContainerImage::new(image.as_str()).unwrap(),
            dev_container_attach: DevContainerAttachIdentity::for_project_root(
                &std::env::current_dir().unwrap(),
            )
            .unwrap(),
            projections: PreparedProjectionSet {
                mounts: Vec::new(),
                environment: Vec::new(),
                files: Vec::new(),
                context_injection: Vec::new(),
                forwarded_secrets: Vec::new(),
                authentication: None,
                managed_codex_requirements: None,
            },
            prior: None,
            rebuild: false,
            cleanup: None,
        };
        let mut provider =
            crate::KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?;
        let effect_failed =
            |error: spacesuit_core::backend::ProviderFailure| crate::KubernetesError {
                reason: crate::KubernetesReason::StateIncompatible,
                detail: error
                    .diagnostic
                    .map_or("shared runtime adapter effect failed", |diagnostic| {
                        diagnostic.detail
                    }),
                may_have_mutated: error.may_have_mutated,
            };
        let effect = RuntimeEffect::new(
            &Id::new("create-environment-check").unwrap(),
            "realize",
            &plan,
        )
        .unwrap();
        let realized =
            reply_loss::create(&client, &deployment, &effect, &request).map_err(effect_failed)?;
        realized
            .envelope
            .validate_integrity(&realized.extension)
            .unwrap();
        let first = realized
            .payload
            .expect("successful realization owns its resource set");
        eprintln!("environment check: first boot admitted");
        assert!(first.application_ready());
        let instance = Id::new("provider-check-app-server").unwrap();
        let (runtime, process) = provider.inspect_codex_process(&first, &instance)?;
        let process = process.expect("admitted Codex process");
        let first_lifetime = provider.codex_process_lifetime(&first, &process)?;
        assert!(!provider.codex_runtime_is_quiescent(&first)?);
        let mut proxy = provider.open_codex_transport(
            &first,
            &process,
            spacesuit_core::backend::RuntimeTransportAccess::New,
        )?;
        let deadline = Instant::now() + Duration::from_secs(8);
        let drain = loop {
            let drain = provider.capture_codex_drain(&first, &process)?;
            if !drain.proxies.is_empty() {
                break drain;
            }
            assert!(
                Instant::now() < deadline,
                "actual Codex proxy did not connect"
            );
            thread::sleep(Duration::from_millis(25));
        };
        while !provider.drain_codex(&first, &drain)? {
            assert!(
                Instant::now() < deadline,
                "captured Codex lifetimes did not drain"
            );
            thread::sleep(Duration::from_millis(25));
        }
        proxy.terminate();
        let stop_codex = AppServerRequest::new(
            first.clone(),
            instance.clone(),
            process.process_generation,
            runtime.runtime_digest.clone(),
        )
        .unwrap();
        let stopped_response = provider
            .stop_app_server(&effect, stop_codex.clone())
            .map_err(effect_failed)?;
        stopped_response
            .envelope
            .validate_integrity(&stopped_response.extension)
            .unwrap();
        assert!(!stopped_response.extension.application_ready);
        assert!(
            stopped_response
                .extension
                .physical
                .as_ref()
                .unwrap()
                .primary
                .app_server_processes
                .is_empty()
        );
        let stopped_codex = stopped_response.payload.unwrap();
        assert!(!stopped_codex.running);
        assert!(provider.codex_runtime_is_quiescent(&first)?);
        use spacesuit_core::projections::{AuthenticationSnapshot, SecretBytes, SourceVersion};
        let projection = serde_json::from_value(json!({
            "projectionId":"provider-file-check", "targetClaimIdDigest":Digest::of_bytes(b"file-claim"),
            "targetPath":"/workspace/provider-file-check.txt", "permissions":384,
            "sourceVersion":SourceVersion::parse(format!("auth-source-{}", "1".repeat(32))).unwrap(),
            "integrityDigest":Digest::of_bytes(b"publication-check"), "content":"cHVibGljYXRpb24tY2hlY2s="
        })).unwrap();
        let records = provider
            .reconcile_projection_files(&first, &[], vec![projection])
            .expect("shared file publication through Kubernetes exec");
        assert_eq!(records.len(), 1);
        assert!(
            !provider
                .has_authentication(&first)
                .expect("observe absent authentication")
        );
        let snapshot = AuthenticationSnapshot::new(
            "provider-auth-check",
            Digest::of_bytes(b"plan"),
            Digest::of_bytes(b"auth-claim"),
            "/home/developer/.codex/auth.json",
            None,
            SecretBytes::new(
                br#"{"auth_mode":"apikey","OPENAI_API_KEY":"qualification-placeholder"}"#.to_vec(),
            )
            .unwrap(),
        )
        .unwrap();
        provider
            .publish_authentication(&first, snapshot.clone())
            .expect("publish authentication fixture");
        assert!(
            provider
                .authentication_matches(&first, &snapshot)
                .expect("compare authentication fixture")
        );
        assert!(
            provider
                .has_authentication(&first)
                .expect("observe authentication fixture")
        );
        provider
            .reconcile_codex_managed_requirements(&first, None)
            .expect("reconcile absent managed requirements");
        let start_codex = AppServerRequest::new(
            first.clone(),
            instance.clone(),
            process.process_generation + 1,
            runtime.runtime_digest.clone(),
        )
        .unwrap();
        let started_response = provider
            .start_app_server(&effect, start_codex.clone())
            .map_err(effect_failed)?;
        started_response
            .envelope
            .validate_integrity(&started_response.extension)
            .unwrap();
        assert!(started_response.extension.application_ready);
        assert_eq!(
            started_response
                .extension
                .physical
                .as_ref()
                .unwrap()
                .app_server_process_generation as u64,
            start_codex.process_generation
        );
        let next_codex = started_response.payload.unwrap();
        assert!(next_codex.running);
        assert_ne!(
            provider.codex_process_lifetime(&first, &next_codex)?,
            first_lifetime
        );
        assert_eq!(
            provider.set_codex_running(&effect, &start_codex, true)?,
            next_codex
        );
        assert!(
            provider
                .set_codex_running(&effect, &stop_codex, false)
                .is_err()
        );
        eprintln!("environment check: Codex drain and restart preserved the boot");
        let first_physical = first.physical().unwrap();
        let select = |resources: &crate::KubernetesResourceSet| {
            let pod = resources
                .handles()
                .iter()
                .find(|handle| handle.kind == crate::ResourceKind::Pod)
                .unwrap();
            client
                .select_pod(
                    &deployment,
                    &deployment.workload_namespace,
                    &pod.name,
                    &ObjectName::new("environment").unwrap(),
                )
                .unwrap()
        };
        let selected = select(&first);
        reply_loss::exec_loss(&client, &deployment, &selected);
        let desktop_key =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH";
        let ssh = provider.start_environment_ssh(
            &first,
            &next_codex,
            Some(desktop_key.as_bytes()),
            None,
        )?;
        assert!(first.accepts_ssh_endpoint(&ssh.endpoint));
        assert!(ssh.radio_endpoint.is_none());
        assert_eq!(
            provider.restore_environment_ssh(
                &first,
                &next_codex,
                Some(desktop_key.as_bytes()),
                None,
                1,
                &ssh
            )?,
            ssh
        );
        let mut forwarding = client.forward_ssh(&deployment, &selected)?;
        forwarding
            .set_deadline(Instant::now() + Duration::from_secs(5))
            .unwrap();
        let mut banner = [0_u8; 8];
        forwarding
            .take_stdout()
            .unwrap()
            .read_exact(&mut banner)
            .unwrap();
        assert_eq!(&banner, b"SSH-2.0-");
        forwarding.terminate();
        eprintln!("environment check: projected SSH identity and API forwarding answered");
        let run = |selected: &PodSelection, script: &str| {
            let output = client
                .exec_captured(
                    &deployment,
                    selected,
                    &["/bin/sh".into(), "-c".into(), script.into()],
                    zeroize::Zeroizing::new(Vec::new()),
                    4096,
                    Duration::from_secs(20),
                    CancellationToken::default(),
                )
                .unwrap();
            assert_eq!(
                output.exit_code,
                Some(0),
                "environment filesystem assertion failed"
            );
        };
        run(
            &selected,
            "test \"$(cat /workspace/provider-file-check.txt)\" = publication-check; test \"$(stat -c %u:%a /workspace/provider-file-check.txt)\" = 1000:600; test \"$(stat -c %u:%a /home/developer/.codex/auth.json)\" = 1000:600",
        );
        run(
            &selected,
            "set -eu; sudo /bin/sh -c 'printf retained > /etc/spacesuit-persistence-check'; printf workspace > /workspace/retained; printf temporary > /tmp/ephemeral; sync -f /workspace/retained; test $(id -u) = 1000",
        );
        let probe = client.exec_captured(
            &deployment,
            &selected,
            &[
                "/bin/sh".into(),
                "-c".into(),
                r#"set -eu
test -x "$1" && test -x /usr/bin/timeout || exit 14
test "$("$1" --version)" = "codex-cli $2" || exit 10
probe_home=/home/developer/.spacesuit-nested-probe
probe_work=/workspace/.spacesuit-nested-probe
test ! -e "$probe_home" && test ! -L "$probe_home" && test ! -e "$probe_work" && test ! -L "$probe_work" || exit 11
trap 'rm -f -- "$probe_home" "$probe_work" || exit 16' EXIT
printf protected > "$probe_home"
nested=0
/usr/bin/timeout --kill-after=2s 10s "$1" sandbox -C /workspace -P :workspace -- /bin/sh -c 'printf allowed > "$1" && { printf forbidden > "$2" || :; }' nested-probe "$probe_work" "$probe_home" || nested=$?
printf '%s\n' "$nested"
case "$nested" in 0) ;; 124|137|126|127) exit 15;; *) exit 12;; esac
test "$(cat "$probe_work")" = allowed && test "$(cat "$probe_home")" = protected || exit 13
"#.into(),
                "nested-sandbox".into(),
                runtime.installed_path.clone(),
                runtime.release.clone(),
            ],
            zeroize::Zeroizing::default(),
            4096,
            Duration::from_secs(20),
            CancellationToken::default(),
        );
        let exit = probe.as_ref().ok().and_then(|output| {
            let text = std::str::from_utf8(&output.stdout).ok()?;
            text.lines().last()?.parse::<i32>().ok()
        });
        nested_sandbox = (
            runtime.release.clone(),
            exit,
            match probe.ok().and_then(|output| output.exit_code) {
                Some(0) if exit == Some(0) => "COMPATIBLE reason=canaries",
                Some(12) if exit.is_some() => "INCOMPATIBLE reason=sandbox-exit",
                Some(13) if exit == Some(0) => "INCOMPATIBLE reason=canary-violation",
                Some(15) => "BLOCKED reason=timeout-or-command",
                _ => "BLOCKED reason=incomplete",
            },
        );
        let stop_effect =
            RuntimeEffect::new(&Id::new("stop-environment-check").unwrap(), "stop", &plan).unwrap();
        let stopped = provider.stop_environment(&stop_effect, &first)?;
        eprintln!("environment check: retained stop completed");
        assert!(stopped.compute_stopped());
        let restarted = provider.start_environment(
            &RuntimeEffect::new(
                &Id::new("restart-environment-check").unwrap(),
                "start",
                &plan,
            )
            .unwrap(),
            &stopped,
        )?;
        assert!(restarted.application_ready());
        eprintln!("environment check: retained restart admitted");
        assert_eq!(
            restarted.primary_ownership().resource_id,
            first.primary_ownership().resource_id
        );
        assert_ne!(
            restarted.physical().unwrap().pod_uid,
            first_physical.pod_uid
        );
        assert_ne!(
            restarted.physical().unwrap().primary.admission_nonce_digest,
            first_physical.primary.admission_nonce_digest
        );
        assert_eq!(
            restarted.physical().unwrap().storage[0].claim_uid,
            first_physical.storage[0].claim_uid
        );
        run(
            &select(&restarted),
            "set -eu; test $(cat /etc/spacesuit-persistence-check) = retained; test $(cat /workspace/retained) = workspace; test ! -e /tmp/ephemeral",
        );
        let workloads: Api<k8s_openapi::api::apps::v1::StatefulSet> = Api::namespaced(
            client.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let workload = restarted
            .handles()
            .iter()
            .find(|handle| handle.kind == crate::ResourceKind::StatefulSet)
            .unwrap();
        let current = client.call(
            "verify retained template",
            false,
            workloads.get(workload.name.as_str()),
        )?;
        assert!(
            current
                .spec
                .unwrap()
                .template
                .spec
                .unwrap()
                .init_containers
                .is_none()
        );
        let stopped = provider.stop_environment(&stop_effect, &restarted)?;
        let mut replacement = request.clone();
        replacement.prior = Some(stopped);
        replacement.image = ContainerImage::new(replacement_image.as_str()).unwrap();
        replacement.image_root_layout = Some(fixture_image_layout(replacement_image.as_str()));
        let refresh_operation = Id::new("replace-environment-image-check").unwrap();
        let refresh_effect = RuntimeEffect::new(&refresh_operation, "realize", &plan).unwrap();
        let refreshed = provider
            .realize_environment(&refresh_effect, &replacement)
            .map_err(effect_failed)?
            .payload
            .unwrap();
        assert!(refreshed.application_ready());
        assert_eq!(refreshed.image(), &replacement.image);
        assert!(restarted.lineage_matches(&refreshed, None));
        for retained in restarted.handles().iter().filter(|handle| {
            matches!(
                handle.kind,
                crate::ResourceKind::StatefulSet | crate::ResourceKind::PersistentVolumeClaim
            )
        }) {
            let observed = refreshed
                .handles()
                .iter()
                .find(|handle| handle.kind == retained.kind && handle.scope == retained.scope)
                .unwrap();
            assert_eq!(observed.uid, retained.uid);
        }
        assert!(
            provider
                .authentication_matches(&refreshed, &snapshot)
                .unwrap()
        );
        run(
            &select(&refreshed),
            "set -eu; test $(cat /etc/spacesuit-image-selection) = replacement-check; test ! -e /etc/spacesuit-persistence-check; test $(cat /workspace/retained) = workspace; test $(cat /workspace/provider-file-check.txt) = publication-check",
        );
        eprintln!(
            "environment check: offline image replacement preserved exact storage and acknowledged data"
        );
        // Replaying the original request after losing its successful response
        // must preserve both the admitted boot and newly acknowledged OS changes.
        run(
            &select(&refreshed),
            "sudo /bin/sh -c 'printf acknowledged > /etc/spacesuit-after-image-refresh'; sync -f /etc/spacesuit-after-image-refresh",
        );
        let replay = provider
            .realize_environment(&refresh_effect, &replacement)
            .map_err(effect_failed)?
            .payload
            .unwrap();
        assert_eq!(replay.primary_ownership(), refreshed.primary_ownership());
        assert_eq!(
            replay.compute_instance_id(),
            refreshed.compute_instance_id()
        );
        run(
            &select(&replay),
            "test $(cat /etc/spacesuit-after-image-refresh) = acknowledged",
        );
        let mut current = replay;
        let mut final_plan = plan.clone();
        for storage in ["volume", "container"] {
            let mut configured = project_configuration.clone();
            configured["storage"] = json!({"workspace":storage,"codex_home":storage});
            let configuration =
                ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&configured).unwrap())
                    .unwrap()
                    .with_kubernetes_backend(&deployment.backend_configuration()?)
                    .unwrap();
            let transfer_plan = compile_plan(&configuration);
            let operation = Id::new(format!("transfer-storage-{storage}")).unwrap();
            let effect = RuntimeEffect::new(&operation, "realize", &transfer_plan).unwrap();
            let mut transfer = replacement.clone();
            transfer.workspace =
                spacesuit_core::workspace::prepare_workspace(&configuration, &transfer_plan)
                    .unwrap();
            transfer.configuration = configuration;
            transfer.prior = Some(current.clone());
            let next = provider
                .realize_environment(&effect, &transfer)
                .map_err(effect_failed)?
                .payload
                .unwrap();
            assert!(next.application_ready());
            assert!(current.lineage_matches(&next, None));
            assert_eq!(
                next.primary_ownership().resource_id,
                current.primary_ownership().resource_id
            );
            let environment_claim = |resources: &crate::KubernetesResourceSet| {
                resources
                    .handles()
                    .iter()
                    .find(|handle| handle.scope == crate::ResourceScope::Environment)
                    .unwrap()
                    .uid
                    .clone()
            };
            assert_eq!(environment_claim(&next), environment_claim(&current));
            assert_eq!(
                next.physical().unwrap().storage.len(),
                if storage == "volume" { 3 } else { 1 }
            );
            assert_eq!(next.has_pending_storage_transfer(), storage == "container");
            assert!(provider.authentication_matches(&next, &snapshot).unwrap());
            run(
                &select(&next),
                "set -eu; test $(cat /workspace/retained) = workspace; test $(cat /workspace/provider-file-check.txt) = publication-check; test $(cat /etc/spacesuit-after-image-refresh) = acknowledged; test $(stat -c %u:%a /workspace/provider-file-check.txt) = 1000:600; printf acknowledged > /workspace/after-storage-transfer; sync -f /workspace/after-storage-transfer",
            );
            let replay = provider
                .realize_environment(&effect, &transfer)
                .map_err(effect_failed)?
                .payload
                .unwrap();
            assert_eq!(replay.compute_instance_id(), next.compute_instance_id());
            run(
                &select(&replay),
                "test $(cat /workspace/after-storage-transfer) = acknowledged",
            );
            for retired in replay.retired_claims() {
                assert!(client.inspect_resource(&deployment, retired)?.is_some());
            }
            // Exercise the same persisted record shape consumed by shared import.
            let saved: crate::KubernetesResourceSet =
                serde_json::from_slice(&serde_json::to_vec(&replay).unwrap()).unwrap();
            current = RuntimeProvider::complete_storage_transfer(&mut provider, &saved)
                .map_err(effect_failed)?;
            assert!(!current.has_pending_storage_transfer());
            for retired in saved.retired_claims() {
                assert!(client.inspect_resource(&deployment, retired)?.is_none());
            }
            assert_eq!(current.compute_instance_id(), replay.compute_instance_id());
            eprintln!(
                "environment check: {storage} storage transfer, replay and old-claim retirement passed"
            );
            final_plan = transfer_plan;
        }
        let stopped = provider.stop_environment(
            &RuntimeEffect::new(
                &Id::new("stop-after-storage-transfers").unwrap(),
                "stop",
                &final_plan,
            )
            .unwrap(),
            &current,
        )?;
        reply_loss::remove(&client, &deployment, &final_plan, &stopped)?;
        // K33 reuses this installation after its default environment is gone.
        use spacesuit_admission_supervisor::{AdmissionState, EXECUTABLE};
        use spacesuit_core::network_control::{
            KernelNetworkProgram, KubernetesNetworkRole, KubernetesPolicyServices,
            KubernetesProgramDisposition, KubernetesProgramState,
        };
        use std::sync::{Arc, Mutex};
        let mut document = project_configuration.clone();
        document["project"]["name"] = json!("provider-admission-check");
        document["network"]["mode"] = json!("default-deny");
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&document).unwrap())
                .unwrap()
                .with_kubernetes_backend(&deployment.backend_configuration()?)
                .unwrap();
        let strong_plan = compile_plan(&configuration);
        let mut strong = request.clone();
        strong.workspace =
            spacesuit_core::workspace::prepare_workspace(&configuration, &strong_plan).unwrap();
        strong.codex_egress = Some(
            spacesuit_core::network_control::resolve_active_codex_egress(
                &configuration,
                spacesuit_core::projections::CodexAuthenticationMode::ApiKey,
            )
            .unwrap(),
        );
        strong.configuration = configuration;
        let mut retained = None;
        let mut previous_boot = None::<(crate::ObjectUid, String, crate::ObjectUid, Digest)>;
        for fault in [
            "primary-kernel",
            "policy-kernel",
            "engine",
            "container",
            "control",
        ] {
            let saved = Arc::new(Mutex::new(None));
            let witness = Arc::new(Mutex::new(None));
            let calls = Arc::new(Mutex::new((None::<http::Request<Vec<u8>>>, 0usize)));
            let (api, forwarded) = (client.api.clone(), calls.clone());
            let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
                let (api, forwarded) = (api.clone(), forwarded.clone());
                async move {
                    {
                        let mut calls = forwarded.lock().unwrap();
                        if calls.0.as_ref().is_some_and(|expected| {
                            request.method() == expected.method() && request.uri() == expected.uri()
                        }) {
                            calls.1 += 1;
                        }
                    }
                    api.send(request).await
                }
            });
            let observed = {
                let _entered = crate::client::executor()?.enter();
                KubernetesClient::with_test_api(
                    client.runtime_id.clone(),
                    kube::Client::new(service, deployment.workload_namespace.name.as_str()),
                )
            };
            let mut provider = crate::KubernetesRuntimeProvider::new(observed, deployment.clone())?;
            let (recorded, captured, fault_client, fault_deployment, observed_calls) = (
                saved.clone(),
                witness.clone(),
                client.clone(),
                deployment.clone(),
                calls.clone(),
            );
            provider.set_progress_recorder(Some(Arc::new(move |_, resources| {
                let (client, deployment) = (&fault_client, &fault_deployment);
                *recorded.lock().unwrap() = Some(resources.clone());
                if resources.network_targets().len() != 2 || captured.lock().unwrap().is_some() {
                    return Ok(());
                }
                let targets = [
                    KubernetesNetworkRole::Environment,
                    KubernetesNetworkRole::Policy,
                ]
                .map(|role| {
                    resources
                        .network_targets()
                        .iter()
                        .find(|retained| retained.target.role == role)
                        .unwrap()
                        .clone()
                });
                let mut selected = [
                    crate::ResourceScope::Compute,
                    crate::ResourceScope::PolicyPod,
                ]
                .map(|scope| {
                    let pod = resources
                        .handles()
                        .iter()
                        .find(|handle| {
                            handle.kind == crate::ResourceKind::Pod && handle.scope == scope
                        })
                        .unwrap();
                    let container = if scope == crate::ResourceScope::Compute {
                        "environment"
                    } else {
                        "policy"
                    };
                    let selected = client
                        .select_pod(
                            deployment,
                            &deployment.workload_namespace,
                            &pod.name,
                            &ObjectName::new(container).unwrap(),
                        )
                        .unwrap();
                    assert_eq!(selected.uid, pod.uid);
                    selected
                });
                let mut primary = inspect_primary(client, deployment, &selected[0])
                    .expect("K33 complete closed primary unavailable");
                assert_eq!(primary.state, AdmissionState::Closed);
                assert!(primary.app_server_processes.is_empty());
                let policy = inspect_policy(client, deployment, &selected[1]);
                assert!(!policy.healthy && policy.binding.is_none() && policy.peer.is_none());
                let (facts, code) = exec(
                    client,
                    deployment,
                    &selected[0],
                    &[EXECUTABLE, "observe-network"],
                );
                assert_eq!(code, 0);
                let networks = [
                    serde_json::from_str::<PrimaryNetworkFacts>(&facts).unwrap(),
                    policy.network.clone(),
                ];
                let engines = targets.each_ref().map(|retained| {
                    let engine = client
                        .network_engine_on_node(deployment, &retained.target.node_name)
                        .unwrap();
                    assert_eq!(engine.name, retained.engine_pod);
                    assert_eq!(engine.uid, retained.engine_uid);
                    engine
                });
                for index in 0..2 {
                    let target = &targets[index].target;
                    assert_eq!(target.pod_uid, selected[index].uid.as_str());
                    assert_eq!(
                        target.container_id.as_deref(),
                        Some(selected[index].container_id.as_str())
                    );
                    let nonce = if index == 0 {
                        primary.admission_nonce_digest.as_str()
                    } else {
                        policy.nonce.as_str()
                    };
                    assert_eq!(
                        target.admission_nonce_digest.as_ref().unwrap().as_str(),
                        nonce
                    );
                    let (namespace, interfaces) = networks[index]
                        .bind(&target.node_name, &target.pod_addresses)
                        .unwrap();
                    assert_eq!(target.network_namespace_identity_digest, namespace);
                    assert_eq!(target.interface_inventory_digest, interfaces);
                }
                let pods: Api<Pod> =
                    Api::namespaced(client.api.clone(), selected[0].namespace.name.as_str());
                observed_calls.lock().unwrap().0 = Some(
                    kube::core::Request::new(pods.resource_url())
                        .exec(
                            selected[0].name.as_str(),
                            [EXECUTABLE, "open"],
                            &kube::api::AttachParams {
                                container: Some("environment".into()),
                                stdin: true,
                                stdout: true,
                                stderr: true,
                                tty: false,
                                ..Default::default()
                            },
                        )
                        .unwrap(),
                );
                match fault {
                    "primary-kernel" | "policy-kernel" => {
                        let index = usize::from(fault == "policy-kernel");
                        let node = &targets[index].target.node_name;
                        let before: serde_json::Value = serde_json::from_str(&node_nft(
                            deployment,
                            &engines[index],
                            node,
                            &networks[index],
                            &["--json", "list", "ruleset"],
                        ))
                        .unwrap();
                        assert!(
                            !before["nftables"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|entry| entry["table"]["family"] == "inet"
                                    && entry["table"]["name"] == "spacesuit")
                        );
                        let drop_all = KernelNetworkProgram::drop_all().unwrap();
                        node_nft_input(
                            deployment,
                            &engines[index],
                            node,
                            &networks[index],
                            &["--json", "--file", "-"],
                            drop_all.installation(false).unwrap(),
                        );
                        let after = serde_json::from_str(&node_nft(
                            deployment,
                            &engines[index],
                            node,
                            &networks[index],
                            &["--json", "list", "ruleset"],
                        ))
                        .unwrap();
                        assert!(drop_all.matches_observation(&after).unwrap());
                    }
                    "engine" => {
                        let old = client
                            .network_engine_hello(deployment, &engines[0])
                            .unwrap();
                        let pods: Api<Pod> =
                            Api::namespaced(client.api.clone(), engines[0].namespace.name.as_str());
                        client
                            .call(
                                "replace exact K33 engine",
                                true,
                                pods.delete(
                                    engines[0].name.as_str(),
                                    &DeleteParams {
                                        preconditions: Some(Preconditions {
                                            uid: Some(engines[0].uid.as_str().into()),
                                            resource_version: None,
                                        }),
                                        ..Default::default()
                                    },
                                ),
                            )
                            .unwrap();
                        let deadline = Instant::now() + Duration::from_secs(120);
                        loop {
                            if let Ok(current) =
                                client.network_engine_on_node(deployment, &engines[0].node_name)
                                && current.uid != engines[0].uid
                            {
                                let hello =
                                    client.network_engine_hello(deployment, &current).unwrap();
                                assert_ne!(current.container_id, engines[0].container_id);
                                assert_ne!(
                                    hello.engine.incarnation_digest,
                                    old.engine.incarnation_digest
                                );
                                assert_eq!(current.node_name, engines[0].node_name);
                                break;
                            }
                            assert!(
                                Instant::now() < deadline,
                                "K33 engine replacement not observed"
                            );
                            thread::sleep(Duration::from_millis(200));
                        }
                    }
                    "container" => {
                        // The command can lose its reply when PID 1 exits; only the new boot is evidence.
                        let _ = client.exec_captured(
                            deployment,
                            &selected[0],
                            &[EXECUTABLE.into(), "close".into()],
                            zeroize::Zeroizing::new(
                                serde_json::to_vec(&spacesuit_admission_supervisor::CloseRequest {
                                    admission_nonce_digest: primary.admission_nonce_digest.clone(),
                                })
                                .unwrap(),
                            ),
                            1024,
                            Duration::from_secs(8),
                            CancellationToken::default(),
                        );
                        let deadline = Instant::now() + Duration::from_secs(120);
                        loop {
                            if let Ok(current) = client.select_pod(
                                deployment,
                                &selected[0].namespace,
                                &selected[0].name,
                                &selected[0].container_name,
                            ) && current.container_id != selected[0].container_id
                            {
                                assert_eq!(current.uid, selected[0].uid);
                                assert!(current.restart_count > selected[0].restart_count);
                                if let Some(next) = inspect_primary(client, deployment, &current) {
                                    assert_ne!(
                                        next.admission_nonce_digest,
                                        primary.admission_nonce_digest
                                    );
                                    assert_eq!(next.state, AdmissionState::Closed);
                                    assert!(next.app_server_processes.is_empty());
                                    selected[0] = current;
                                    primary = next;
                                    break;
                                }
                            }
                            assert!(
                                Instant::now() < deadline,
                                "K33 container replacement not observed"
                            );
                            thread::sleep(Duration::from_millis(200));
                        }
                    }
                    "control" => (),
                    _ => unreachable!(),
                }
                *captured.lock().unwrap() =
                    Some((selected, primary, policy, engines, networks, targets));
                Ok(())
            })));
            let operation = Id::new(format!("admission-{fault}")).unwrap();
            let effect = RuntimeEffect::new(&operation, "admission", &strong_plan).unwrap();
            let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let result = match &retained {
                    Some(resources) => provider.start_environment(&effect, resources),
                    None => provider
                        .realize_environment(&effect, &strong)
                        .map_err(effect_failed)
                        .map(|response| response.payload.unwrap()),
                };
                let (selected, primary, mut policy, engines, networks, targets) = witness
                    .lock()
                    .unwrap()
                    .take()
                    .expect("K33 did not reach the captured admission boundary");
                let boot = (
                    selected[0].uid.clone(),
                    primary.admission_nonce_digest.clone(),
                    selected[1].uid.clone(),
                    policy.nonce.clone(),
                );
                if let Some(previous) = &previous_boot {
                    assert_ne!(boot.0, previous.0);
                    assert_ne!(boot.1, previous.1);
                    assert_ne!(boot.2, previous.2);
                    assert_ne!(boot.3, previous.3);
                }
                previous_boot = Some(boot);
                assert_eq!(calls.lock().unwrap().1, usize::from(fault == "control"));
                if fault == "control" {
                    let resources = result.expect("K33 positive admission failed");
                    assert!(resources.application_ready());
                    let network = &resources.physical().unwrap().network;
                    assert_eq!(network.program_state, KubernetesProgramState::Matched);
                    assert_eq!(
                        network.program_disposition,
                        KubernetesProgramDisposition::Installed
                    );
                    assert_eq!(network.policy_services, KubernetesPolicyServices::Healthy);
                    assert_eq!(
                        resources.policy_network().unwrap().program_state,
                        KubernetesProgramState::Matched
                    );
                    assert_eq!(
                        inspect_primary(&client, &deployment, &selected[0])
                            .unwrap()
                            .admission_nonce_digest,
                        primary.admission_nonce_digest
                    );
                    *saved.lock().unwrap() = Some(resources);
                } else {
                    assert!(result.is_err(), "K33 fault was admitted: {fault}");
                    client.check_pod(&deployment, &selected[0]).unwrap();
                    assert_eq!(
                        inspect_primary(&client, &deployment, &selected[0]),
                        Some(primary)
                    );
                    if matches!(fault, "primary-kernel" | "policy-kernel") {
                        let bad = usize::from(fault == "policy-kernel");
                        let targets = targets.map(|retained| retained.target);
                        let observations = [0, 1].map(|index| {
                            let mut request: NetworkEngineRequest =
                                serde_json::from_value(crate::test_support::network_request())
                                    .unwrap();
                            request.runtime_id = deployment.runtime_id.clone();
                            request.workload_namespace_uid =
                                deployment.workload_namespace.uid.clone();
                            request.operation = NetworkEngineOperation::Inspect;
                            request.desired = None;
                            request.target = Some(targets[index].clone());
                            let executable = client
                                .network_engine_executable(&deployment, &engines[index])
                                .unwrap();
                            let response = engine_request(
                                &client,
                                &deployment,
                                &engines[index],
                                &executable,
                                &request,
                            );
                            assert_eq!(
                                response.result.state,
                                if index == bad {
                                    NetworkEngineState::DropAllPendingQuiescence
                                } else {
                                    NetworkEngineState::Installed
                                }
                            );
                            response.result.observation.unwrap()
                        });
                        let observed = &observations[bad];
                        let drop_all = KernelNetworkProgram::drop_all().unwrap();
                        assert_eq!(observed.program_state, KubernetesProgramState::Mismatched);
                        assert_eq!(
                            observed.program_disposition,
                            KubernetesProgramDisposition::DropAll
                        );
                        assert_eq!(observed.program_digest.as_ref(), Some(drop_all.digest()));
                        let kernel = serde_json::from_str(&node_nft(
                            &deployment,
                            &engines[bad],
                            &targets[bad].node_name,
                            &networks[bad],
                            &["--json", "list", "ruleset"],
                        ))
                        .unwrap();
                        assert!(drop_all.matches_observation(&kernel).unwrap());
                        assert_eq!(
                            observations[0].binding.bindings.policy,
                            observations[1].binding.bindings.policy
                        );
                        assert_eq!(
                            observations[1].binding.bindings.policy_peer.as_ref(),
                            Some(&targets[0])
                        );
                        if bad == 0 {
                            policy.healthy = true;
                            policy.binding = observations[1].binding.bindings.policy.clone();
                            policy.peer = Some(targets[0].clone());
                        }
                        assert_eq!(inspect_policy(&client, &deployment, &selected[1]), policy);
                    }
                }
            }));
            provider.set_progress_recorder(None);
            let stop_operation = Id::new(format!("stop-admission-{fault}")).unwrap();
            let stop = RuntimeEffect::new(&stop_operation, "stop", &strong_plan).unwrap();
            // Preserve the exact installation on returned errors or panics during cleanup.
            preserve_installation = true;
            let stopped = saved
                .lock()
                .unwrap()
                .take()
                .ok_or_else(|| {
                    crate::KubernetesError::new(
                        crate::KubernetesReason::FencingRequired,
                        "K33 owned boot progress was not captured",
                    )
                })
                .and_then(|resources| provider.stop_environment(&stop, &resources))?;
            if fault == "control" || attempt.is_err() {
                reply_loss::remove(&client, &deployment, &strong_plan, &stopped)?;
            }
            preserve_installation = false;
            if let Err(panic) = attempt {
                std::panic::resume_unwind(panic);
            }
            retained = Some(stopped);
            eprintln!("K33 {fault}: admission and exact boot cleanup passed");
        }
        Ok(())
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    if let Ok(Err(error)) = &result {
        eprintln!("environment check: {error:?}");
        let pods: Api<Pod> = Api::namespaced(
            client.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        if let Ok(observed) = client.call(
            "inspect failed test boot",
            false,
            pods.list(&Default::default()),
        ) {
            for pod in observed.items {
                if let Some(status) = &pod.status {
                    for container in status.container_statuses.iter().flatten() {
                        eprintln!(
                            "environment check: primary restart count {}, exit {:?}",
                            container.restart_count,
                            container
                                .last_state
                                .as_ref()
                                .and_then(|state| state.terminated.as_ref())
                                .map(|exit| exit.exit_code)
                        );
                    }
                }
                if let Some(name) = &pod.metadata.name {
                    for previous in [false, true] {
                        let params = kube::api::LogParams {
                            container: Some("environment".into()),
                            previous,
                            limit_bytes: Some(2048),
                            ..Default::default()
                        };
                        let logs = pods.logs(name, &params);
                        if let Ok(log) = client.call("read fixed supervisor failure", false, logs) {
                            for line in log
                                .lines()
                                .filter(|line| line.starts_with("Spacesuit admission supervisor"))
                            {
                                eprintln!("{line}");
                            }
                        }
                    }
                }
            }
        }
    }
    if preserve_installation {
        cleanup.namespaces.clear();
        panic!(
            "K33 cleanup ownership unresolved; installation {} retained",
            deployment.runtime_id
        );
    }
    let removed = (|| -> Result<(), crate::KubernetesError> {
        let targets = client.installation_removal_targets(&deployment)?;
        let nodes = client.node_removal_targets(&deployment)?;
        client.set_installation_removing(&deployment, true)?;
        client.remove_installation_claims(&deployment, &targets)?;
        client.remove_node_files(&deployment, &nodes)?;
        client.stop_node_engine(&deployment, &nodes.engine_uid)?;
        client.remove_installation_namespaces(&deployment, &targets)?;
        client.retire_storage_configuration(&deployment)?;
        cleanup.namespaces.clear();
        Ok(())
    })();
    removed.expect("environment-check installation cleanup incomplete");
    eprintln!(
        "T004 nested sandbox: release={} exit={:?} result={}; cleanup=complete",
        nested_sandbox.0, nested_sandbox.1, nested_sandbox.2
    );
    match result {
        Ok(result) => result.expect("real environment adapter did not pass"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

#[test]
#[ignore = "requires the explicit local k3d fixture and imported candidate image digests"]
fn installation_qualifies_storage_sandbox_and_packet_protection_on_each_node() {
    // The actual setup implementation must produce its evidence, including
    // cross-node storage reuse, and reclaim its temporary check resources.
    maintenance::single_installation();
    let (client, facts, mut deployment, mut cleanup) =
        installed_engine_fixture("installation-check");
    let image = ImagePin::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap()).unwrap();
    let operation = Id::new("qualify-storage-and-sandbox").unwrap();
    let qualified = (|| {
        client.prepare_storage(&deployment)?;
        let digest = client.qualify_installation(&deployment, &facts, &image, &operation)?;
        let pods: Api<Pod> = Api::namespaced(
            client.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let pods = client.call(
            "verify setup check Pod cleanup",
            false,
            pods.list(&kube::api::ListParams::default()),
        )?;
        assert!(
            pods.items.is_empty(),
            "setup returned with a temporary Pod present"
        );
        let claims: Api<k8s_openapi::api::core::v1::PersistentVolumeClaim> = Api::namespaced(
            client.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let claims = client.call(
            "verify setup check claim cleanup",
            false,
            claims.list(&kube::api::ListParams::default()),
        )?;
        assert_eq!(
            claims.items.len(),
            1,
            "only the installation source claim remains"
        );
        assert_eq!(claims.items[0].metadata.name.as_deref(), Some("sources"));
        assert_ne!(digest, deployment.default_runtime.qualification_digest);
        deployment.default_runtime.qualification_digest = digest.clone();
        assert_eq!(client.install_controller_workload(&deployment)?, None);
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            let reply = client.exchange_controller_admin(
                &deployment,
                zeroize::Zeroizing::new(br#"{"kind":"query-installation-quota"}"#.to_vec()),
                false,
                CancellationToken::default(),
            );
            if let Ok(reply) = reply
                && reply.exit_code == Some(0)
                && serde_json::from_slice::<serde_json::Value>(&reply.stdout).ok()
                    == Some(json!({"kind":"installation-quota", "quota":deployment.quotas}))
            {
                break;
            }
            if Instant::now() >= deadline {
                return Err(crate::KubernetesError::new(
                    crate::KubernetesReason::SchedulingBlocked,
                    "installed Controller did not answer private administration",
                ));
            }
            thread::sleep(Duration::from_millis(500));
        }
        eprintln!("installation check: installed Controller answered private administration");
        let system_pods: Api<Pod> = Api::namespaced(
            client.api.clone(),
            deployment.system_namespace.name.as_str(),
        );
        let before = client.call(
            "read installed Controller identity",
            false,
            system_pods.get("controller-0"),
        )?;
        client.install_controller_workload(&deployment)?;
        let projects = client.exchange_controller_admin(
            &deployment,
            zeroize::Zeroizing::new(br#"{"kind":"list-projects"}"#.to_vec()),
            false,
            CancellationToken::default(),
        )?;
        assert_eq!(projects.exit_code, Some(0));
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&projects.stdout).unwrap(),
            json!({"kind":"projects", "projects":[]}),
        );
        let after = client.call(
            "verify repeated installation retains Controller",
            false,
            system_pods.get("controller-0"),
        )?;
        assert_eq!(before.metadata.uid, after.metadata.uid);
        let process_identity = |pod: Pod| {
            pod.status
                .and_then(|status| status.container_statuses)
                .unwrap()
                .into_iter()
                .map(|status| (status.name, status.container_id, status.restart_count))
                .collect::<Vec<_>>()
        };
        assert_eq!(process_identity(before), process_identity(after));
        eprintln!("installation check: repeated setup retained the Controller process");
        maintenance::check(&client, &deployment)?;
        maintenance::remove(&client, &deployment, &facts.profile)?;
        cleanup.namespaces.clear();
        Ok::<_, crate::KubernetesError>(digest)
    })();
    cleanup.finish();
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        match client.retire_storage_configuration(&deployment) {
            Ok(()) => break,
            Err(error)
                if error.reason == crate::KubernetesReason::StorageUnavailable
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(200));
            }
            Err(error) => panic!("installation cleanup failed: {error}"),
        }
    }
    qualified.expect("real installation qualification did not pass");
}

#[test]
#[ignore = "requires explicit local k3d, imported pins and Pod access to native loopback through host.docker.internal"]
fn namespace_engine_installs_inspects_cuts_drift_and_removes_one_target() {
    let setting = |key| std::env::var(key).expect("explicit engine qualification setting");
    let executable = Digest::try_from(setting("SPACESUIT_K8S_ENGINE_EXECUTABLE")).unwrap();
    let image = ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap();
    let (client, facts, deployment, mut cleanup) = installed_engine_fixture("engine-check");
    // Preserve installation bindings on failure so exact node cleanup remains
    // possible; namespace deletion alone leaves the installed node profile.
    let namespaces = std::mem::take(&mut cleanup.namespaces);
    let runtime = deployment.runtime_id.clone();
    let node = &facts.nodes[0].name;
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        if facts.nodes.iter().all(|node| {
            client
                .network_engine_on_node(&deployment, &node.name)
                .is_ok()
        }) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "engine installation did not become ready on every eligible node"
        );
        thread::sleep(Duration::from_millis(500));
    }
    let engine = client.network_engine_on_node(&deployment, node).unwrap();
    let pods: Api<Pod> = Api::namespaced(
        client.api.clone(),
        deployment.workload_namespace.name.as_str(),
    );
    let pod: Pod = serde_json::from_value(json!({
        "apiVersion":"v1", "kind":"Pod", "metadata":{"name":"kernel-target", "annotations":{
            "spacesuit.dev/runtime-id":runtime, "spacesuit.dev/namespace-uid":deployment.workload_namespace.uid
        }},
        "spec":{"nodeName":node, "hostUsers":false, "automountServiceAccountToken":false,
            "enableServiceLinks":false, "restartPolicy":"Never", "terminationGracePeriodSeconds":1,
            "securityContext":{"runAsUser":1000,"runAsGroup":1000},
            "containers":[{"name":"environment", "image":image,
                "imagePullPolicy":"IfNotPresent", "command":["/usr/bin/sleep","3600"],
                "resources":{"requests":{"cpu":"50m","memory":"64Mi"},"limits":{"cpu":"250m","memory":"128Mi"}},
                "securityContext":{"allowPrivilegeEscalation":false,"readOnlyRootFilesystem":true,"capabilities":{"drop":["ALL"]}}
            }]}
    })).unwrap();
    let created = client
        .call(
            "create bounded kernel fixture",
            true,
            pods.create(&PostParams::default(), &pod),
        )
        .unwrap();
    let pod_uid = created.metadata.uid.unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let (selected, pod) = loop {
        let observed = client
            .call("observe kernel fixture", false, pods.get("kernel-target"))
            .unwrap();
        assert_eq!(observed.metadata.uid.as_deref(), Some(pod_uid.as_str()));
        if observed
            .status
            .as_ref()
            .and_then(|status| status.pod_ip.as_ref())
            .is_some()
            && let Ok(selected) = client.select_pod(
                &deployment,
                &deployment.workload_namespace,
                &ObjectName::new("kernel-target").unwrap(),
                &ObjectName::new("environment").unwrap(),
            )
        {
            break (selected, observed);
        }
        assert!(Instant::now() < deadline, "kernel fixture did not start");
        thread::sleep(Duration::from_millis(200));
    };
    // Exercise real SDK binary capture, including output before stdin is read
    // and EOF while stdout remains open. This uses only the owned packet fixture.
    let bytes: Vec<u8> = (0..=255).cycle().take(128 * 1024).collect();
    let captured = client
        .exec_captured(
            &deployment,
            &selected,
            &[
                "/bin/sh".into(),
                "-c".into(),
                "head -c 65537 /dev/zero; cat; printf '\\377stderr' >&2; exit 7".into(),
            ],
            zeroize::Zeroizing::new(bytes.clone()),
            4 * 1024 * 1024,
            Duration::from_secs(15),
            CancellationToken::default(),
        )
        .unwrap();
    let mut expected = vec![0; 65_537];
    expected.extend_from_slice(&bytes);
    assert_eq!(captured.exit_code, Some(7));
    assert!(
        captured.stdout == expected,
        "captured binary stdout or EOF was not preserved"
    );
    assert_eq!(captured.stderr, b"\xffstderr");

    let (identity_json, code) = exec(
        &client,
        &deployment,
        &selected,
        &[
            "/usr/local/bin/spacesuit-admission-supervisor",
            "observe-network",
        ],
    );
    assert_eq!(code, 0);
    let network_facts: PrimaryNetworkFacts = serde_json::from_str(&identity_json).unwrap();
    let addresses =
        vec![IpAddress::parse("ipv4", pod.status.unwrap().pod_ip.as_ref().unwrap()).unwrap()];
    let (namespace_digest, interface_digest) = network_facts.bind(node, &addresses).unwrap();
    let mut request: NetworkEngineRequest =
        serde_json::from_value(crate::test_support::network_request()).unwrap();
    request.runtime_id = runtime.clone();
    request.workload_namespace_uid = deployment.workload_namespace.uid.clone();
    let desired = request.desired.as_mut().unwrap();
    desired.target.runtime_id = NetworkId::new(runtime.as_str()).unwrap();
    desired.target.workload_namespace_uid = deployment.workload_namespace.uid.as_str().into();
    desired.target.node_name = node.clone();
    desired.target.pod_uid = pod_uid.clone();
    desired.target.container_id = Some(selected.container_id.clone());
    desired.target.pod_addresses = addresses;
    desired.target.network_namespace_identity_digest = namespace_digest;
    desired.target.interface_inventory_digest = interface_digest.clone();
    // This test Pod is a packet fixture, not a supervised project admission.
    desired.target.admission_nonce_digest = None;
    desired.target.supervisor_identity_digest = None;
    let NetworkPlan::BaselineIsolation(plan) = &mut desired.plan else {
        panic!("baseline test")
    };
    plan.workload_namespace_uid = deployment.workload_namespace.uid.as_str().into();
    plan.system_namespace_uid = deployment.system_namespace.uid.as_str().into();
    plan.engine_namespace_uid = deployment.network_engine.namespace.uid.as_str().into();
    plan.interface_inventory_digest = interface_digest;
    plan.protected_addresses = deployment.network.protected_addresses();
    plan.protected_cidrs = deployment.network.protected_cidrs();
    plan.selected_dns_addresses = deployment.network.dns_service_ips.clone();
    let target = desired.target.clone();
    let IpAddress::Ipv4 {
        address: api_address,
    } = deployment.network.api_endpoint_ips[0]
    else {
        panic!("the local qualification cell uses an IPv4 hosting API")
    };
    let api = format!("https://{api_address}:6443/version");
    let curl = |url: &str| {
        exec(
            &client,
            &deployment,
            &selected,
            &[
                "/usr/bin/curl",
                "-4",
                "-ksS",
                "--max-time",
                "3",
                "--output",
                "/dev/null",
                url,
            ],
        )
        .1
    };
    assert_eq!(
        curl(&api),
        0,
        "hosting API positive control was not reachable"
    );
    assert_eq!(
        curl("https://example.com"),
        0,
        "ordinary egress positive control failed"
    );
    let response = engine_request(&client, &deployment, &engine, &executable, &request);
    if response.result.state != NetworkEngineState::Installed {
        let kernel = node_nft(
            &deployment,
            &engine,
            node,
            &network_facts,
            &["--json", "list", "ruleset"],
        );
        let observed: serde_json::Value = serde_json::from_str(&kernel).unwrap();
        let desired = request.desired.as_ref().unwrap();
        let NetworkPlan::BaselineIsolation(plan) = &desired.plan else {
            unreachable!()
        };
        let expected = desired
            .bindings
            .compile_baseline(plan, &desired.target, &response.engine)
            .unwrap();
        eprintln!(
            "kernel observation after failed apply: {} bytes, matches expected program: {:?}",
            kernel.len(),
            expected.matches_observation(&observed)
        );
    }
    assert_eq!(
        response.result.state,
        NetworkEngineState::Installed,
        "apply observation: {:?}",
        response.result.observation.as_ref().map(|observation| (
            observation.program_state,
            observation.program_disposition,
            observation.program_digest.is_some()
        ))
    );
    assert_ne!(curl(&api), 0, "baseline allowed the protected hosting API");
    assert_eq!(
        curl("https://example.com"),
        0,
        "baseline blocked ordinary egress or selected DNS"
    );
    request.operation = NetworkEngineOperation::Inspect;
    request.desired = None;
    request.target = Some(target.clone());
    assert_eq!(
        engine_request(&client, &deployment, &engine, &executable, &request)
            .result
            .state,
        NetworkEngineState::Installed
    );

    // K35: keep one allowed TCP connection across drift. The native origin
    // offers bytes on the same accepted socket; API stdin controls only timing.
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let mut held = client
        .exec_stream(
            &deployment,
            &selected,
            &[
                "/usr/bin/timeout",
                "45",
                "/bin/bash",
                "--noprofile",
                "--norc",
                "-c",
                r#"set -eu
exec 3<>"/dev/tcp/host.docker.internal/$1"
printf 'connected\n' >&3
IFS= read -r -t 10 before <&3
test "$before" = before-drift
printf 'before-drift\n'
IFS= read -r -t 30 control
test "$control" = after-sent
if IFS= read -r -N 1 -t 4 after <&3; then
    printf 'unexpected-stream-byte\n'
    exit 1
else
    test "$?" -gt 128
fi
printf 'cutoff-confirmed\n'
"#,
                "held-stream-check",
                &port,
            ]
            .map(str::to_owned),
            true,
            false,
        )
        .unwrap();
    held.set_deadline(Instant::now() + Duration::from_secs(45))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut origin = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "held-stream positive control could not reach the native loopback origin"
                );
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => panic!("held-stream origin failed: {error}"),
        }
    };
    drop(listener);
    origin.set_nonblocking(false).unwrap();
    origin.set_nodelay(true).unwrap();
    origin
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    origin
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut connected = [0; 10];
    origin.read_exact(&mut connected).unwrap();
    assert_eq!(&connected, b"connected\n");
    origin.write_all(b"before-drift\n").unwrap();
    let mut held_input = held.take_stdin().unwrap();
    let mut held_output = held.take_stdout().unwrap();
    let mut before = [0; 13];
    held_output.read_exact(&mut before).unwrap();
    assert_eq!(&before, b"before-drift\n");
    assert!(held.try_wait().unwrap().is_none());

    // Trusted-node fault injection uses the installed image's exact nft binary.
    // No raw-rule command is added to the production engine protocol.
    node_nft(
        &deployment,
        &engine,
        node,
        &network_facts,
        &["delete", "table", "inet", "spacesuit"],
    );
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let result = engine_request(&client, &deployment, &engine, &executable, &request);
        if result.result.state == NetworkEngineState::DropAllPendingQuiescence {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "observed drift did not install drop-all"
        );
        thread::sleep(Duration::from_millis(100));
    }
    // Successful write means the origin offered these bytes; it does not prove
    // packet delivery. The peer must time out, rather than report EOF/refusal.
    origin.write_all(b"after-drift\n").unwrap();
    held_input.write_all(b"after-sent\n").unwrap();
    drop(held_input);
    let mut after = Vec::new();
    held_output.take(65).read_to_end(&mut after).unwrap();
    assert_eq!(after, b"cutoff-confirmed\n");
    let deadline = Instant::now() + Duration::from_secs(5);
    let exit = loop {
        if let Some(exit) = held.try_wait().unwrap() {
            break exit;
        }
        assert!(
            Instant::now() < deadline,
            "held-stream exit was not observed"
        );
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(exit.exit_code, Some(0));
    held.terminate();
    drop(origin);
    client.check_pod(&deployment, &selected).unwrap();
    eprintln!(
        "held stream: pre-drift bytes arrived; after drop-all the same origin socket offered new bytes and the peer read timed out"
    );
    assert_ne!(
        curl("https://example.com"),
        0,
        "drop-all left ordinary traffic open"
    );
    let deletion = DeleteParams {
        preconditions: Some(Preconditions {
            uid: Some(pod_uid),
            resource_version: None,
        }),
        ..Default::default()
    };
    client
        .call(
            "terminate exact packet fixture",
            true,
            pods.delete("kernel-target", &deletion),
        )
        .unwrap();
    let container = selected.container_id.strip_prefix("containerd://").unwrap();
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let tasks = command(&[
            "--context",
            &context,
            "exec",
            node,
            "ctr",
            "-n",
            "k8s.io",
            "tasks",
            "list",
        ]);
        let current = client
            .call(
                "confirm exact packet fixture Pod absence",
                false,
                pods.get_opt("kernel-target"),
            )
            .unwrap();
        if let Some(pod) = &current {
            assert_eq!(pod.metadata.uid.as_deref(), Some(selected.uid.as_str()));
        }
        if current.is_none()
            && !tasks
                .lines()
                .any(|line| line.split_whitespace().next() == Some(container))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "fixture termination was not confirmed"
        );
        thread::sleep(Duration::from_millis(200));
    }
    request.operation = NetworkEngineOperation::Remove;
    request.target = None;
    request.quiesced = Some(QuiescedNetworkTarget {
        target,
        termination: NetworkTermination::Confirmed,
        termination_evidence_digest: Digest::of_text(
            "normal UID-fenced deletion and task absence on the bound node",
        ),
    });
    assert_eq!(
        engine_request(&client, &deployment, &engine, &executable, &request)
            .result
            .state,
        NetworkEngineState::Removed
    );
    assert_eq!(
        engine_request(&client, &deployment, &engine, &executable, &request)
            .result
            .state,
        NetworkEngineState::Absent
    );
    let node_cleanup = client
        .node_removal_targets(&deployment)
        .and_then(|targets| {
            client.remove_node_files(&deployment, &targets)?;
            client.stop_node_engine(&deployment, &targets.engine_uid)
        });
    if let Err(error) = node_cleanup {
        // Preserve the exact installation bindings if supported cleanup is incomplete.
        cleanup.namespaces.clear();
        panic!("packet fixture node cleanup is incomplete; installation retained: {error}");
    }
    cleanup.namespaces = namespaces;
    cleanup.finish();
}
