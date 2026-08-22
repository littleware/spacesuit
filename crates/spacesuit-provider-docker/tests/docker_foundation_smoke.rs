use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::json;
use spacesuit_core::{
    backend::{ProviderRequest, ProviderStatus, invoke},
    configuration::Digest,
    host_control::{Id, Journal},
    workspace::{PreparedWorkspace, WorkspacePlan},
};
use spacesuit_provider_docker::{
    CapturedExecRequest, ContainerImage, DockerFoundationProvider, DockerFoundationRequest,
    DockerFoundationResponse, DockerProduct, DockerResourceSet, DockerTarget,
    EnsureWorkspaceRequest,
};

const TIMESTAMP: &str = "2026-08-22T12:00:00Z";

#[test]
#[ignore = "requires SPACESUIT_WP005_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_foundation_preserves_the_local_workspace() {
    let context = std::env::var("SPACESUIT_WP005_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP005_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP005_DOCKER_IMAGE")
            .expect("SPACESUIT_WP005_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp005-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let journal_directory = temporary_directory(serial);
    fs::create_dir(&journal_directory).unwrap();
    let mut journal = Journal::open(journal_directory.join("operations.jsonl")).unwrap();
    let plan = local_plan();

    let mut provider = DockerFoundationProvider::new(target.clone());
    let discovery = invoke_operation(
        &mut provider,
        &mut journal,
        "discover-1",
        "discover-target",
        DockerFoundationRequest::Discover,
    );
    match discovery.payload {
        DockerFoundationResponse::Discovery(value) => {
            assert_eq!(value.target.fingerprint(), target.fingerprint());
            assert_eq!(value.operating_system, "linux");
            assert_eq!(value.architecture, "amd64");
        }
        _ => panic!("provider did not return Docker discovery"),
    }
    let first = invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-1",
        "ensure-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner.clone(),
                environment.clone(),
                nonce.clone(),
                image.clone(),
                "developer",
                PreparedWorkspace::Local(plan.clone()),
            )
            .unwrap(),
        ),
    );
    let resources = workspace_response(first);
    cleanup.track(&resources);
    assert!(!resources.running);

    let started = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-1",
        "start-workspace",
        DockerFoundationRequest::Start(resources),
    ));
    assert!(started.running);

    let branch = exec(
        &mut provider,
        &mut journal,
        "exec-branch",
        started.clone(),
        ["git", "symbolic-ref", "--short", "HEAD"],
    );
    assert_eq!(branch.exit_code, Some(0));
    assert_eq!(branch.stdout, b"main\n");

    let remotes = exec(
        &mut provider,
        &mut journal,
        "exec-remotes",
        started.clone(),
        ["git", "remote"],
    );
    assert_eq!(remotes.exit_code, Some(0));
    assert!(remotes.stdout.is_empty());

    let touched = exec(
        &mut provider,
        &mut journal,
        "exec-touch",
        started.clone(),
        ["touch", "/workspace/wp005-persistence-sentinel"],
    );
    assert_eq!(touched.exit_code, Some(0));

    let stopped = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-1",
        "stop-workspace",
        DockerFoundationRequest::Stop(started),
    ));
    assert!(!stopped.running);
    drop(provider);

    let mut restarted_provider = DockerFoundationProvider::new(target);
    let inspected = workspace_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "inspect-1",
        "inspect-workspace",
        DockerFoundationRequest::Inspect(stopped.clone()),
    ));
    assert!(!inspected.running);
    let restarted = workspace_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "start-2",
        "start-workspace",
        DockerFoundationRequest::Start(inspected),
    ));
    let persisted = exec(
        &mut restarted_provider,
        &mut journal,
        "exec-persisted",
        restarted.clone(),
        ["test", "-f", "/workspace/wp005-persistence-sentinel"],
    );
    assert_eq!(persisted.exit_code, Some(0));

    let reused = workspace_response(invoke_operation(
        &mut restarted_provider,
        &mut journal,
        "ensure-2",
        "ensure-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner,
                environment,
                nonce,
                image,
                "developer",
                PreparedWorkspace::Local(plan),
            )
            .unwrap(),
        ),
    ));
    assert_eq!(reused.volume_ownership, restarted.volume_ownership);
    assert_eq!(reused.container_ownership, restarted.container_ownership);

    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(journal_directory).unwrap();
}

fn invoke_operation(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    operation: &str,
    intent: &str,
    payload: DockerFoundationRequest,
) -> spacesuit_core::backend::ProviderResponse<DockerFoundationResponse> {
    let response = invoke(
        provider,
        journal,
        TIMESTAMP,
        TIMESTAMP,
        ProviderRequest {
            operation_id: Id::new(operation).unwrap(),
            idempotency_key: Id::new(format!("{operation}-key")).unwrap(),
            intent_digest: Digest::of_text(intent),
            payload,
        },
    )
    .unwrap();
    assert_eq!(response.status, ProviderStatus::Succeeded);
    response
}

fn workspace_response(
    response: spacesuit_core::backend::ProviderResponse<DockerFoundationResponse>,
) -> DockerResourceSet {
    match response.payload {
        DockerFoundationResponse::Workspace(resources) => *resources,
        _ => panic!("provider did not return workspace resources"),
    }
}

fn exec<const N: usize>(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    operation: &str,
    resources: DockerResourceSet,
    argv: [&str; N],
) -> spacesuit_provider_docker::CapturedExecResult {
    let response = invoke_operation(
        provider,
        journal,
        operation,
        operation,
        DockerFoundationRequest::Exec(
            CapturedExecRequest::new(resources, argv.into_iter().map(str::to_owned).collect())
                .unwrap(),
        ),
    );
    match response.payload {
        DockerFoundationResponse::Exec(result) => result,
        _ => panic!("provider did not return captured exec output"),
    }
}

fn local_plan() -> WorkspacePlan {
    serde_json::from_value(json!({
        "workspaceId": "workspace-1",
        "runtimePath": "/workspace",
        "creation": {"mode": "local-only", "initialBranch": "main"},
        "durability": "durable",
        "pushPolicy": "disabled-until-user-configures"
    }))
    .unwrap()
}

fn temporary_directory(serial: u128) -> PathBuf {
    std::env::temp_dir().join(format!("spacesuit-wp005-smoke-{serial}"))
}

struct OwnedCleanup {
    context: String,
    owner: Id,
    nonce: Id,
    names: Vec<(ResourceKind, String)>,
    finished: bool,
}

impl OwnedCleanup {
    fn new(context: String, owner: Id, nonce: Id) -> Self {
        Self {
            context,
            owner,
            nonce,
            names: Vec::new(),
            finished: false,
        }
    }

    fn track(&mut self, resources: &DockerResourceSet) {
        self.names = vec![
            (ResourceKind::Container, resources.container_name.clone()),
            (ResourceKind::Volume, resources.volume_name.clone()),
        ];
    }

    fn finish(&mut self) {
        assert!(
            self.cleanup(),
            "owned Docker smoke resources were not removed"
        );
        self.finished = true;
    }

    fn cleanup(&self) -> bool {
        let mut names = self.names.clone();
        for kind in [ResourceKind::Container, ResourceKind::Volume] {
            for name in list_owned(&self.context, kind, &self.owner, &self.nonce) {
                if !names.iter().any(|entry| entry == &(kind, name.clone())) {
                    names.push((kind, name));
                }
            }
        }
        let mut complete = true;
        for (kind, name) in &names {
            let labels = inspect_labels(&self.context, *kind, name);
            let owned = labels.as_ref().is_some_and(|labels| {
                labels.get("dev.spacesuit.owner") == Some(&self.owner.to_string())
                    && labels.get("dev.spacesuit.creation-nonce") == Some(&self.nonce.to_string())
            });
            if !owned {
                continue;
            }
            let noun = match kind {
                ResourceKind::Container => "container",
                ResourceKind::Volume => "volume",
            };
            let status = Command::new("docker")
                .args(["--context", &self.context, noun, "rm", "--force", name])
                .status()
                .expect("Docker cleanup command starts");
            complete &= status.success();
        }
        complete
    }
}

impl Drop for OwnedCleanup {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.cleanup();
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ResourceKind {
    Container,
    Volume,
}

fn list_owned(context: &str, kind: ResourceKind, owner: &Id, nonce: &Id) -> Vec<String> {
    let noun = match kind {
        ResourceKind::Container => "container",
        ResourceKind::Volume => "volume",
    };
    let mut arguments = vec![
        "--context".to_owned(),
        context.to_owned(),
        noun.to_owned(),
        "ls".to_owned(),
    ];
    if kind == ResourceKind::Container {
        arguments.push("--all".to_owned());
    }
    arguments.extend([
        "--filter".to_owned(),
        format!("label=dev.spacesuit.owner={owner}"),
        "--filter".to_owned(),
        format!("label=dev.spacesuit.creation-nonce={nonce}"),
        "--format".to_owned(),
        match kind {
            ResourceKind::Container => "{{json .Names}}",
            ResourceKind::Volume => "{{json .Name}}",
        }
        .to_owned(),
    ]);
    let Ok(output) = Command::new("docker").args(arguments).output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

fn inspect_labels(
    context: &str,
    kind: ResourceKind,
    name: &str,
) -> Option<std::collections::BTreeMap<String, String>> {
    let noun = match kind {
        ResourceKind::Container => "container",
        ResourceKind::Volume => "volume",
    };
    let expression = match kind {
        ResourceKind::Container => "{{json .Config.Labels}}",
        ResourceKind::Volume => "{{json .Labels}}",
    };
    let output = Command::new("docker")
        .args([
            "--context",
            context,
            noun,
            "inspect",
            "--format",
            expression,
            name,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}
