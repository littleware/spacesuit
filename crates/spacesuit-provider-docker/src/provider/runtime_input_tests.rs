//! TC-CON-HOST-CONTROL-003 C07 and TC-INT-HOST-CONTROL-001 I11.
use super::*;
use crate::DockerEndpointKind;
use serde_json::{Value, json};
use spacesuit_core::configuration::{ConfigurationDocument, TargetAccess};
use spacesuit_core::projections::RuntimeLiveBinding;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

type Calls = Arc<Mutex<Vec<Vec<String>>>>;
struct Answers {
    calls: Calls,
    outcomes: VecDeque<Result<CommandOutput, ()>>,
}
impl CommandRunner for Answers {
    fn run(&mut self, args: &[String]) -> Result<CommandOutput, ()> {
        assert!(
            args.ends_with(&strings(["version", "--format", "{{json .Server}}"]))
                || args.ends_with(&strings(["info", "--format", "{{json .}}"])),
            "input checks must use supervised commands"
        );
        self.calls.lock().unwrap().push(args.to_vec());
        self.outcomes
            .pop_front()
            .expect("unexpected discovery command")
    }
    fn run_with_input(&mut self, args: &[String], input: Vec<u8>) -> Result<CommandOutput, ()> {
        assert!(input.is_empty());
        self.calls.lock().unwrap().push(args.to_vec());
        self.outcomes.pop_front().expect("unexpected Docker effect")
    }
}
fn output(exit: i32, bytes: impl AsRef<[u8]>) -> Result<CommandOutput, ()> {
    Ok(CommandOutput {
        exit_code: Some(exit),
        stdout: bytes.as_ref().into(),
        stderr: vec![],
    })
}
fn definition() -> PreparedProjectDefinition {
    let config = ConfigurationDocument::from_yaml_bytes(
        b"schema_version: '1'\nproject:\n  name: input-check\nworkspace:\n  mode: local-only\n",
    )
    .unwrap();
    serde_json::from_value(json!({
        "runtimeId":"runtime", "projectId":"input-check",
        "configuration":config.runtime_configuration().unwrap(),
        "imageIdentity":Digest::of_text("image"), "platform":"linux/amd64",
        "projectQuota":{"maxEnvironments":4,"maxRunningEnvironments":4},
        "projections":[], "liveBindings":[]
    }))
    .unwrap()
}
fn image(def: &PreparedProjectDefinition) -> Value {
    json!([{"Id":def.image_identity, "Os":"linux", "Architecture":"amd64",
        "Config":{"Labels":{"io.github.littleware.spacesuit.contract":"1"}}}])
}
fn provider(outcomes: Vec<Result<CommandOutput, ()>>) -> (DockerFoundationProvider, Calls) {
    let calls = Arc::new(Mutex::new(vec![]));
    let target = DockerTarget::new_for_host_endpoint(
        DockerProduct::DockerDesktop,
        "desktop-linux",
        DockerEndpointKind::WindowsNamedPipe,
    )
    .unwrap();
    let mut provider = DockerFoundationProvider::with_runner(
        target,
        Box::new(Answers {
            calls: calls.clone(),
            outcomes: outcomes.into(),
        }),
    );
    provider.execution_context = Id::new("default").unwrap();
    (provider, calls)
}
fn operation() -> Id {
    Id::new("input-check-operation").unwrap()
}

pub(crate) fn cancellation_inventory_provider(
    target: DockerTarget,
    fail_at: Option<usize>,
    present_at: Option<usize>,
) -> (DockerFoundationProvider, Calls) {
    struct Inventory {
        calls: Calls,
        fail_at: Option<usize>,
        present_at: Option<usize>,
    }
    impl CommandRunner for Inventory {
        fn run(&mut self, args: &[String]) -> Result<CommandOutput, ()> {
            assert_eq!(args[3], "ls", "cancellation inspection must be read-only");
            assert!(matches!(
                args[2].as_str(),
                "container" | "volume" | "network"
            ));
            let mut calls = self.calls.lock().unwrap();
            let index = calls.len();
            calls.push(args.to_vec());
            if self.fail_at == Some(index) {
                return Err(());
            }
            let bytes = if self.present_at == Some(index) {
                match args.iter().find_map(|arg| {
                    arg.strip_prefix("name=^/")
                        .and_then(|name| name.strip_suffix('$'))
                }) {
                    Some(name) => serde_json::to_vec(name).unwrap(),
                    None => b"owned-resource\n".to_vec(),
                }
            } else {
                Vec::new()
            };
            output(0, bytes)
        }
        fn run_with_input(&mut self, args: &[String], input: Vec<u8>) -> Result<CommandOutput, ()> {
            assert!(input.is_empty());
            self.run(args)
        }
    }
    let calls = Arc::new(Mutex::new(Vec::new()));
    let provider = DockerFoundationProvider::with_runner(
        target,
        Box::new(Inventory {
            calls: calls.clone(),
            fail_at,
            present_at,
        }),
    );
    (provider, calls)
}

fn discovery_answers(product: DockerProduct, architecture: &str) -> Vec<Result<CommandOutput, ()>> {
    let name = match product {
        DockerProduct::DockerDesktop => "Docker Desktop",
        DockerProduct::OrbStack => "OrbStack",
    };
    vec![
        output(0, serde_json::to_vec(&json!({"Platform":{"Name":name},"Version":"29.8.0","ApiVersion":"1.53","Os":"linux","Arch":architecture})).unwrap()),
        output(0, serde_json::to_vec(&json!({"ServerVersion":"29.8.0","OperatingSystem":name,"OSType":"linux","Architecture":architecture,"Driver":"overlayfs","DriverStatus":[],"SecurityOptions":[],"Runtimes":{"nvidia":{}}})).unwrap()),
    ]
}

pub(crate) fn launch_input_provider(
    target: DockerTarget,
    definition: Option<&PreparedProjectDefinition>,
) -> (DockerFoundationProvider, Calls) {
    let mut outcomes = discovery_answers(target.product(), "amd64");
    if let Some(definition) = definition {
        outcomes.extend([
            output(0, b"\"linux\""),
            output(0, b""),
            output(0, serde_json::to_vec(&image(definition)).unwrap()),
        ]);
    }
    let (mut provider, calls) = provider(outcomes);
    provider.target = target;
    provider.mounted_engine = true;
    (provider, calls)
}

// TC-INT-HOST-CONTROL-001 I01: discovery inside the Linux Controller uses
// its registered desktop target and engine, without a native OS dependency.
#[test]
fn i01_mounted_discovery_preserves_the_registered_host_target() {
    for (product, endpoint, architecture, expected_os, expected_arch, gpu) in [
        (
            DockerProduct::DockerDesktop,
            DockerEndpointKind::WindowsNamedPipe,
            "amd64",
            DockerHostOperatingSystem::Windows,
            DockerHostArchitecture::Amd64,
            true,
        ),
        (
            DockerProduct::DockerDesktop,
            DockerEndpointKind::UnixSocket,
            "arm64",
            DockerHostOperatingSystem::Macos,
            DockerHostArchitecture::Arm64,
            false,
        ),
        (
            DockerProduct::DockerDesktop,
            DockerEndpointKind::UnixSocket,
            "amd64",
            DockerHostOperatingSystem::Macos,
            DockerHostArchitecture::Amd64,
            false,
        ),
        (
            DockerProduct::OrbStack,
            DockerEndpointKind::UnixSocket,
            "aarch64",
            DockerHostOperatingSystem::Macos,
            DockerHostArchitecture::Arm64,
            false,
        ),
        (
            DockerProduct::OrbStack,
            DockerEndpointKind::UnixSocket,
            "x86_64",
            DockerHostOperatingSystem::Macos,
            DockerHostArchitecture::Amd64,
            false,
        ),
    ] {
        let (mut provider, calls) = provider(discovery_answers(product, architecture));
        provider.target =
            DockerTarget::new_for_host_endpoint(product, "registered-host", endpoint).unwrap();
        provider.mounted_engine = true;
        let response = Provider::invoke(
            &mut provider,
            ProviderRequest {
                operation_id: operation(),
                idempotency_key: operation(),
                intent_digest: Digest::of_text("discovery"),
                payload: DockerFoundationRequest::Discover,
            },
        )
        .unwrap();
        let DockerFoundationResponse::Discovery(observed) = response.payload else {
            panic!("discovery response");
        };
        assert_eq!(observed.target, provider.target);
        assert_eq!(observed.runtime.host_os, expected_os);
        assert_eq!(observed.runtime.host_architecture, expected_arch);
        assert_eq!(observed.runtime.nvidia_gpu_support, gpu);
        assert_eq!(calls.lock().unwrap().len(), 2);
        assert!(
            calls
                .lock()
                .unwrap()
                .iter()
                .all(|call| call.starts_with(&strings(["--context", "default"])))
        );
    }
}

#[test]
fn c07_runtime_bindings_resolve_windows_drives_and_preserve_engine_paths() {
    let (provider, calls) = provider(vec![]);
    for (source, expected) in [
        (
            r"\\?\C:\fixture\read",
            "/run/desktop/mnt/host/c/fixture/read",
        ),
        (
            "D:/other drive/Unicode-é",
            "/run/desktop/mnt/host/d/other drive/Unicode-é",
        ),
        ("/Users/example/live", "/Users/example/live"),
    ] {
        assert_eq!(provider.runtime_live_source(source).unwrap(), expected);
    }
    assert!(
        provider
            .runtime_live_source(r"\\server\share\file")
            .is_err()
    );
    assert!(provider.runtime_live_source("relative/file").is_err());
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn c07_runtime_checks_do_not_submit_unresolved_windows_aliases_to_docker() {
    let mut def = definition();
    def.live_bindings.push(
        RuntimeLiveBinding::new(
            def.runtime_id.clone(),
            def.project_id.clone(),
            Id::new("live").unwrap(),
            r"C:\fixture\source".into(),
            "/workspace/live".into(),
            TargetAccess::ReadWrite,
        )
        .unwrap(),
    );
    let (mut provider, calls) = provider(vec![]);
    assert_eq!(
        provider.check_runtime_project_inputs(&def, &operation()),
        Err(ProjectUnavailableReason::HostDependent)
    );
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn c07_recorded_mount_identity_is_independent_of_controller_os() {
    let def = definition();
    for (source, observed) in [
        (r"\\?\C:\fixture\read", r"C:\fixture\read"),
        (r"\\?\UNC\server\share\read", r"\\server\share\read"),
        ("/Users/Example/live", "/Users/Example/live"),
    ] {
        let binding = RuntimeLiveBinding::new(
            def.runtime_id.clone(),
            def.project_id.clone(),
            Id::new("mount").unwrap(),
            source.into(),
            "/workspace/live".into(),
            TargetAccess::ReadWrite,
        )
        .unwrap();
        assert_eq!(
            Digest::of_text(&normalized_host_mount_source(observed)),
            binding.source_path_digest()
        );
    }
}
fn helper(def: &PreparedProjectDefinition) -> String {
    let digest = Digest::of_json(&json!([def.runtime_id, def.project_id, operation()])).unwrap();
    format!("spacesuit-input-check-{}", &digest.as_str()[7..31])
}
fn probe(def: &PreparedProjectDefinition, target: &DockerTarget) -> Value {
    json!({"id":"a".repeat(64), "image":def.image_identity,
        "labels":{LABEL_OWNER:def.project_id, LABEL_NONCE:operation(),
            LABEL_TARGET:target.fingerprint(), LABEL_RESOURCE_KIND:"runtime-input-probe"}})
}
fn live_definition() -> PreparedProjectDefinition {
    let mut def = definition();
    for (id, source, target, access) in [
        (
            "read",
            "/engine/read",
            "/workspace/read",
            TargetAccess::ReadOnly,
        ),
        (
            "write",
            "/engine/write",
            "/workspace/write",
            TargetAccess::ReadWrite,
        ),
        (
            "auth",
            "/engine/auth",
            "/home/developer/.codex/auth.json",
            TargetAccess::ReadWrite,
        ),
    ] {
        def.live_bindings.push(
            RuntimeLiveBinding::new(
                def.runtime_id.clone(),
                def.project_id.clone(),
                Id::new(id).unwrap(),
                source.into(),
                target.into(),
                access,
            )
            .unwrap(),
        );
    }
    def
}

#[test]
fn c07_i11_input_check_requires_the_exact_compatible_cached_image() {
    let def = definition();
    let mut variants = vec![
        (0, image(&def), Ok(())),
        (
            1,
            Value::Null,
            Err(ProjectUnavailableReason::ImageUnavailable),
        ),
    ];
    for (key, value) in [
        ("Id", json!(Digest::of_text("other"))),
        ("Os", json!("windows")),
        ("Architecture", json!("arm64")),
        ("Config", json!({"Labels":{}})),
    ] {
        let mut wrong = image(&def);
        wrong[0][key] = value;
        variants.push((0, wrong, Err(ProjectUnavailableReason::ImageUnavailable)));
    }
    for (exit, inspected, expected) in variants {
        let (mut provider, calls) = provider(vec![
            output(0, b"\"linux\""),
            output(0, b""),
            output(exit, inspected.to_string()),
        ]);
        assert_eq!(
            provider.check_runtime_project_inputs(&def, &operation()),
            expected
        );
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert!(
            calls
                .iter()
                .all(|call| call[..2] == ["--context", "default"])
        );
        assert_eq!(&calls[2][2..4], ["image", "inspect"]);
        assert_eq!(calls[2].last().unwrap(), def.image_identity.as_str());
    }
}

#[test]
fn c07_i11_input_check_reports_engine_loss_and_invalid_scope() {
    let def = definition();
    for answer in [Err(()), output(1, b""), output(0, b"\"windows\"")] {
        let (mut provider, calls) = provider(vec![answer]);
        assert_eq!(
            provider.check_runtime_project_inputs(&def, &operation()),
            Err(ProjectUnavailableReason::RuntimeUnavailable)
        );
        assert_eq!(calls.lock().unwrap().len(), 1);
    }
    let mut crossed = def.clone();
    crossed.project_id = Id::new("other").unwrap();
    let (mut provider, calls) = provider(vec![]);
    assert_eq!(
        provider.check_runtime_project_inputs(&crossed, &operation()),
        Err(ProjectUnavailableReason::InputUnavailable)
    );
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn c07_input_check_preserves_live_mount_access_and_checks_auth_metadata_only() {
    let def = live_definition();
    let (mut provider, calls) = provider(vec![
        output(0, b"\"linux\""),
        output(0, b""),
        output(0, image(&def).to_string()),
        output(0, b"ready\n"),
        output(0, b""),
    ]);
    assert_eq!(
        provider.check_runtime_project_inputs(&def, &operation()),
        Ok(())
    );
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 5);
    let run = &calls[3];
    for pair in [
        ["container", "run"],
        ["--pull", "never"],
        ["--network", "none"],
        ["--cap-drop", "ALL"],
        ["--user", "developer"],
    ] {
        assert!(run.windows(2).any(|actual| actual == pair));
    }
    let mounts: Vec<_> = run
        .windows(2)
        .filter(|pair| pair[0] == "--mount")
        .map(|pair| pair[1].as_str())
        .collect();
    assert_eq!(
        mounts,
        [
            "type=bind,source=/engine/read,target=/run/spacesuit-input-0,readonly",
            "type=bind,source=/engine/write,target=/run/spacesuit-input-1",
            "type=bind,source=/engine/auth,target=/run/spacesuit-input-2"
        ]
    );
    assert_eq!(
        &run[run.len() - 6..],
        [
            "/run/spacesuit-input-0",
            "ro",
            "/run/spacesuit-input-1",
            "rw",
            "/run/spacesuit-input-2",
            "auth"
        ]
    );
}

#[test]
fn i11_failed_input_probe_cleans_its_exact_id_and_preserves_foreign_resources() {
    let def = live_definition();
    let helper = helper(&def);
    for (lost_reply, foreign, removal_failed) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        let (mut provider, calls) = provider(vec![]);
        let mut observed = probe(&def, provider.target());
        if foreign {
            observed["labels"][LABEL_NONCE] = json!("foreign");
        }
        let mut outcomes = vec![
            output(0, b"\"linux\""),
            output(0, b""),
            output(0, image(&def).to_string()),
            if lost_reply { Err(()) } else { output(1, b"") },
            output(0, serde_json::to_vec(&helper).unwrap()),
            output(0, observed.to_string()),
        ];
        if !foreign {
            outcomes.push(output(if removal_failed { 1 } else { 0 }, b""));
            if !removal_failed {
                outcomes.push(output(0, b""));
            }
        }
        provider.runner = Box::new(Answers {
            calls: calls.clone(),
            outcomes: outcomes.into(),
        });
        assert_eq!(
            provider.check_runtime_project_inputs(&def, &operation()),
            Err(if lost_reply {
                ProjectUnavailableReason::RuntimeUnavailable
            } else {
                ProjectUnavailableReason::InputUnavailable
            })
        );
        let calls = calls.lock().unwrap();
        let removals: Vec<_> = calls
            .iter()
            .filter(|call| call[2..4] == ["container", "rm"])
            .collect();
        assert_eq!(removals.len(), usize::from(!foreign));
        if !foreign {
            assert_eq!(removals[0].last().unwrap(), &"a".repeat(64));
        }
    }
}

#[test]
fn i11_input_check_recovers_its_prior_helper_before_inspecting_inputs() {
    let def = definition();
    let (mut provider, calls) = provider(vec![]);
    let observed = probe(&def, provider.target());
    provider.runner = Box::new(Answers {
        calls: calls.clone(),
        outcomes: vec![
            output(0, b"\"linux\""),
            output(0, serde_json::to_vec(&helper(&def)).unwrap()),
            output(0, observed.to_string()),
            output(0, b""),
            output(0, b""),
            output(0, image(&def).to_string()),
        ]
        .into(),
    });
    assert_eq!(
        provider.check_runtime_project_inputs(&def, &operation()),
        Ok(())
    );
    let calls = calls.lock().unwrap();
    assert_eq!(&calls[3][2..4], ["container", "rm"]);
    assert_eq!(&calls[5][2..4], ["image", "inspect"]);
}
