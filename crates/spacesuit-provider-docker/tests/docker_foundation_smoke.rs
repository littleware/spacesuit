use std::{
    fs,
    net::TcpStream,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::json;
use spacesuit_core::{
    backend::{ProviderRequest, ProviderStatus, invoke},
    codex::{GithubReleaseSource, VersionSelector, resolve_official_pair},
    configuration::Digest,
    host_control::{Id, Journal},
    process::{
        CancellationToken, OutputCapacityReason, SupervisedTermination, SupervisionLimits,
        supervise_child,
    },
    projections::{AuthenticationSnapshot, RefreshDecision, SecretBytes, SourceVersion},
    workspace::{PreparedWorkspace, WorkspacePlan},
};
use spacesuit_provider_docker::{
    AppServerProcess, AppServerRequest, CapturedExecRequest, ContainerImage,
    DockerFoundationProvider, DockerFoundationRequest, DockerFoundationResponse, DockerProduct,
    DockerResourceSet, DockerTarget, EnsureWorkspaceRequest, InstallCodexRequest, RemoteTunnel,
};
use tungstenite::{
    Message,
    client::{IntoClientRequest, client},
    http::HeaderValue,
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

    let literal = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(
                &restarted,
                &[
                    "printf".to_owned(),
                    "%s".to_owned(),
                    "literal && never-a-shell".to_owned(),
                ],
            )
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(literal.termination, SupervisedTermination::Natural);
    assert_eq!(literal.stdout, b"literal && never-a-shell");

    let no_tty = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(&restarted, &["tty".to_owned()])
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(no_tty.termination, SupervisedTermination::Natural);
    assert!(String::from_utf8_lossy(&no_tty.stdout).contains("not a tty"));

    let bounded = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(
                &restarted,
                &[
                    "head".to_owned(),
                    "-c".to_owned(),
                    "65536".to_owned(),
                    "/dev/zero".to_owned(),
                ],
            )
            .unwrap(),
        None,
        SupervisionLimits::new(1024, 2048, Duration::from_secs(5)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(
        bounded.termination,
        SupervisedTermination::Backpressure(OutputCapacityReason::BufferCapacityExhausted)
    );
    assert_eq!(bounded.retained_bytes, 1024);

    let timed_out = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(&restarted, &["sleep".to_owned(), "10".to_owned()])
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_millis(30)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(timed_out.termination, SupervisedTermination::TimedOut);

    let cancellation = CancellationToken::default();
    let trigger = cancellation.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        trigger.cancel();
    });
    let cancelled = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(&restarted, &["sleep".to_owned(), "10".to_owned()])
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        cancellation,
    )
    .unwrap();
    canceller.join().unwrap();
    assert_eq!(cancelled.termination, SupervisedTermination::Cancelled);

    let remaining_processes = supervise_child(
        restarted_provider
            .spawn_tty_free_exec(
                &restarted,
                &["ps".to_owned(), "-eo".to_owned(), "args=".to_owned()],
            )
            .unwrap(),
        None,
        supervision_limits(64 * 1024, Duration::from_secs(5)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(
        remaining_processes.termination,
        SupervisedTermination::Natural
    );
    assert!(
        !String::from_utf8_lossy(&remaining_processes.stdout)
            .lines()
            .any(|line| line.trim() == "sleep 10"),
        "timed-out or cancelled container process was left running"
    );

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

#[test]
#[ignore = "requires SPACESUIT_WP008_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_publishes_codex_authentication_one_way_and_atomically() {
    let context = std::env::var("SPACESUIT_WP008_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP008_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP008_DOCKER_IMAGE")
            .expect("SPACESUIT_WP008_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp008-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = std::env::temp_dir().join(format!("spacesuit-wp008-smoke-{serial}"));
    fs::create_dir(&temporary).unwrap();
    let source = temporary.join("auth.json");
    let first_canary = br#"{"auth":"wp008-first-canary"}"#;
    let second_canary = br#"{"auth":"wp008-second-canary"}"#;
    fs::write(&source, first_canary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target);

    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-wp008",
        "ensure-wp008-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner,
                environment,
                nonce,
                image,
                "developer",
                PreparedWorkspace::Local(local_plan()),
            )
            .unwrap(),
        ),
    ));
    cleanup.track(&resources);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-wp008",
        "start-wp008-workspace",
        DockerFoundationRequest::Start(resources),
    ));

    let first = authentication_snapshot(&source, None);
    let first_version = first.source_version().clone();
    let materialization = provider
        .publish_codex_authentication(&resources, first)
        .unwrap();
    assert!(matches!(
        materialization.decision,
        RefreshDecision::Synchronized {
            previous_version: None,
            ..
        }
    ));
    let rendered = serde_json::to_string(&materialization).unwrap();
    assert!(!rendered.contains("wp008-first-canary"));
    assert!(!rendered.contains(source.to_string_lossy().as_ref()));
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "read-first-auth",
            resources.clone(),
            ["cat", "/home/developer/.codex/auth.json"],
        )
        .stdout,
        first_canary
    );
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "mode-first-auth",
            resources.clone(),
            ["stat", "--format=%a", "/home/developer/.codex/auth.json"],
        )
        .stdout,
        b"600\n"
    );

    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "mutate-container-auth",
            resources.clone(),
            ["truncate", "--size=0", "/home/developer/.codex/auth.json"],
        )
        .exit_code,
        Some(0)
    );
    assert_eq!(fs::read(&source).unwrap(), first_canary);

    fs::write(&source, second_canary).unwrap();
    let second = provider
        .publish_codex_authentication(
            &resources,
            authentication_snapshot(&source, Some(first_version)),
        )
        .unwrap();
    assert!(matches!(
        second.decision,
        RefreshDecision::Synchronized {
            previous_version: Some(_),
            ..
        }
    ));
    assert_eq!(
        exec(
            &mut provider,
            &mut journal,
            "read-refreshed-auth",
            resources.clone(),
            ["cat", "/home/developer/.codex/auth.json"],
        )
        .stdout,
        second_canary
    );
    assert!(
        exec(
            &mut provider,
            &mut journal,
            "find-auth-staging",
            resources,
            [
                "find",
                "/home/developer/.codex",
                "-maxdepth",
                "1",
                "-name",
                "auth.json.spacesuit-staging-*",
                "-print",
            ],
        )
        .stdout
        .is_empty()
    );

    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
}

#[test]
#[ignore = "requires SPACESUIT_WP006_DOCKER_IMAGE and an explicitly selected local Docker context"]
fn native_docker_runs_one_verified_app_server_through_authenticated_loopback() {
    let smoke_started = Instant::now();
    let context = std::env::var("SPACESUIT_WP006_DOCKER_CONTEXT")
        .expect("SPACESUIT_WP006_DOCKER_CONTEXT is required");
    let image = ContainerImage::new(
        std::env::var("SPACESUIT_WP006_DOCKER_IMAGE")
            .expect("SPACESUIT_WP006_DOCKER_IMAGE is required"),
    )
    .unwrap();
    let version =
        std::env::var("SPACESUIT_WP006_CODEX_VERSION").unwrap_or_else(|_| "0.149.0".to_owned());
    let serial = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let owner = Id::new(format!("wp006-smoke-{serial}")).unwrap();
    let environment = Id::new("environment-1").unwrap();
    let nonce = Id::new("creation-1").unwrap();
    let target = DockerTarget::new(DockerProduct::DockerDesktop, context.clone()).unwrap();
    let mut cleanup = OwnedCleanup::new(context, owner.clone(), nonce.clone());
    let temporary = std::env::temp_dir().join(format!("spacesuit-wp006-smoke-{serial}"));
    fs::create_dir(&temporary).unwrap();
    let mut journal = Journal::open(temporary.join("operations.jsonl")).unwrap();
    let mut provider = DockerFoundationProvider::new(target.clone());

    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "ensure-wp006",
        "ensure-wp006-workspace",
        DockerFoundationRequest::EnsureWorkspace(
            EnsureWorkspaceRequest::new(
                owner,
                environment,
                nonce,
                image,
                "developer",
                PreparedWorkspace::Local(local_plan()),
            )
            .unwrap(),
        ),
    ));
    cleanup.track(&resources);
    let resources = workspace_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-wp006",
        "start-wp006-workspace",
        DockerFoundationRequest::Start(resources),
    ));

    let cache_root = temporary.join("codex-cache");
    fs::create_dir(&cache_root).unwrap();
    let selector = VersionSelector::parse(&version).unwrap();
    let mut release_source = GithubReleaseSource::new(&cache_root).unwrap();
    let pair_started = Instant::now();
    let resolved = resolve_official_pair(&mut release_source, &selector, TIMESTAMP).unwrap();
    let pair_elapsed = pair_started.elapsed();
    let runtime_digest = resolved.pair.environment_runtime().digest().clone();
    let installed = invoke_operation(
        &mut provider,
        &mut journal,
        "install-codex",
        "install-verified-codex",
        DockerFoundationRequest::InstallCodex(
            InstallCodexRequest::new(
                resources.clone(),
                cache_root,
                resolved.linux_runtime_path,
                runtime_digest.clone(),
            )
            .unwrap(),
        ),
    );
    let installation = match installed.payload {
        DockerFoundationResponse::CodexInstall(receipt) => receipt,
        _ => panic!("provider did not return the Codex installation receipt"),
    };
    let headless_help = supervise_child(
        provider
            .spawn_headless_codex(
                &resources,
                &installation,
                &["exec".to_owned(), "--json".to_owned(), "--help".to_owned()],
            )
            .unwrap(),
        None,
        supervision_limits(1024 * 1024, Duration::from_secs(10)),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(headless_help.termination, SupervisedTermination::Natural);
    assert_eq!(
        headless_help.process,
        spacesuit_core::process::NativeProcessTermination::Exit { exit_code: 0 }
    );
    assert!(String::from_utf8_lossy(&headless_help.stdout).contains("codex exec"));

    let app_request = AppServerRequest::new(
        resources.clone(),
        Id::new("app-server-1").unwrap(),
        1,
        runtime_digest,
    )
    .unwrap();
    let app_server_started = Instant::now();
    let process = app_server_response(invoke_operation(
        &mut provider,
        &mut journal,
        "start-app-server",
        "start-one-app-server",
        DockerFoundationRequest::StartAppServer(app_request.clone()),
    ));
    let app_server_elapsed = app_server_started.elapsed();
    assert!(process.running);
    assert!(process.pid.is_some());

    let tunnel = RemoteTunnel::start(
        DockerFoundationProvider::new(target),
        resources.clone(),
        process.clone(),
    )
    .unwrap();
    assert_unauthorized(tunnel.endpoint());
    let first_connect_started = Instant::now();
    initialize_probe(tunnel.endpoint(), tunnel.auth_token());
    let first_connect_elapsed = first_connect_started.elapsed();
    let reconnect_started = Instant::now();
    initialize_probe(tunnel.endpoint(), tunnel.auth_token());
    let reconnect_elapsed = reconnect_started.elapsed();
    tunnel.check_health().unwrap();
    drop(tunnel);

    let inspected = app_server_response(invoke_operation(
        &mut provider,
        &mut journal,
        "inspect-app-server",
        "inspect-one-app-server",
        DockerFoundationRequest::InspectAppServer(app_request.clone()),
    ));
    assert_eq!(inspected.pid, process.pid);
    assert!(inspected.running);
    let stopped = app_server_response(invoke_operation(
        &mut provider,
        &mut journal,
        "stop-app-server",
        "stop-one-app-server",
        DockerFoundationRequest::StopAppServer(app_request),
    ));
    assert!(!stopped.running);

    drop(journal);
    cleanup.finish();
    fs::remove_dir_all(temporary).unwrap();
    println!(
        "wp006 timing_ms pair={} app_server={} first_connect={} reconnect={} total={}",
        pair_elapsed.as_millis(),
        app_server_elapsed.as_millis(),
        first_connect_elapsed.as_millis(),
        reconnect_elapsed.as_millis(),
        smoke_started.elapsed().as_millis()
    );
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

fn app_server_response(
    response: spacesuit_core::backend::ProviderResponse<DockerFoundationResponse>,
) -> AppServerProcess {
    match response.payload {
        DockerFoundationResponse::AppServer(process) => process,
        _ => panic!("provider did not return app-server state"),
    }
}

fn initialize_probe(endpoint: &str, token: &str) {
    let address = endpoint.strip_prefix("ws://").unwrap();
    let stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut request = endpoint.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
    );
    let (mut websocket, _) = client(request, stream).unwrap();
    websocket
        .send(Message::Text(
            serde_json::json!({
                "id": 1,
                "method": "initialize",
                "params": {
                    "clientInfo": {
                        "name": "spacesuit-wp006-smoke",
                        "title": "Spacesuit WP-006 smoke",
                        "version": "0.1.0"
                    },
                    "capabilities": {"experimentalApi": true}
                }
            })
            .to_string()
            .into(),
        ))
        .unwrap();
    loop {
        let message = websocket.read().unwrap();
        let Message::Text(message) = message else {
            continue;
        };
        let value: serde_json::Value = serde_json::from_str(&message).unwrap();
        if value.get("id") == Some(&serde_json::json!(1)) {
            assert_eq!(
                value.pointer("/result/platformOs"),
                Some(&serde_json::json!("linux"))
            );
            break;
        }
    }
    websocket
        .send(Message::Text(
            serde_json::json!({"method": "initialized"})
                .to_string()
                .into(),
        ))
        .unwrap();
    websocket.close(None).unwrap();
}

fn assert_unauthorized(endpoint: &str) {
    let address = endpoint.strip_prefix("ws://").unwrap();
    let stream = TcpStream::connect(address).unwrap();
    let mut request = endpoint.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_static("Bearer wrong-token"),
    );
    let error = client(request, stream).unwrap_err();
    match error {
        tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response)) => {
            assert_eq!(
                response.status(),
                tungstenite::http::StatusCode::UNAUTHORIZED
            );
        }
        other => panic!("unexpected unauthorized handshake result: {other}"),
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

fn authentication_snapshot(
    source: &std::path::Path,
    prior_source_version: Option<SourceVersion>,
) -> AuthenticationSnapshot {
    AuthenticationSnapshot::new(
        "codex-owner",
        Digest::of_text("accepted-wp008-plan"),
        Digest::of_text("projection:codex-authentication:codex-owner"),
        "/home/developer/.codex/auth.json",
        prior_source_version,
        SecretBytes::new(fs::read(source).unwrap()).unwrap(),
    )
    .unwrap()
}

fn temporary_directory(serial: u128) -> PathBuf {
    std::env::temp_dir().join(format!("spacesuit-wp005-smoke-{serial}"))
}

fn supervision_limits(bytes: u64, timeout: Duration) -> SupervisionLimits {
    SupervisionLimits::new(bytes, bytes, timeout).unwrap()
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
