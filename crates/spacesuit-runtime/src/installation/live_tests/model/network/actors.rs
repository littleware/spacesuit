//! TC-SEC-BACKEND-KUBERNETES-001: real K15 client, hook and tool origins.
use super::*;
use spacesuit_core::{backend::RuntimeConnection, configuration::Digest};
use spacesuit_provider_kubernetes::KubernetesStream;
use spacesuit_radio::{EnvironmentSession, HubAdminResponse, HubAdminResult};
use std::{io::Read, time::Instant};

const SCRIPT: &str = "/workspace/.k15/probe.sh";
const HOOK: &str = "/bin/bash /workspace/.k15/probe.sh hook";
const HOOK_CONFIG: &str = "[features]\nhooks = true\n[[hooks.SessionStart]]\nmatcher = \"startup\"\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"/bin/bash /workspace/.k15/probe.sh hook\"\ntimeout = 120\nasync = false\n";

fn write(fixture: &InstalledFixture, env: &Environment, path: &str, bytes: &[u8]) {
    let observed = pod_exec(
        fixture,
        &env.pod,
        &[
            "/bin/sh",
            "-c",
            "umask 077; cat > \"$1\" && cat \"$1\"",
            "k15-write",
            path,
        ],
        bytes.to_vec(),
        true,
    );
    assert!(observed.as_slice() == bytes, "K15 upload differs: {path}");
}

pub(super) fn retained_exec(
    provider: &KubernetesRuntimeProvider,
    env: &Environment,
    argv: &[&str],
) -> Vec<u8> {
    let argv = argv
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect::<Vec<_>>();
    let child = provider
        .spawn_tty_free_exec(&env.current.resources, &argv)
        .unwrap();
    let output = spacesuit_core::process::supervise_process(
        child,
        None,
        SupervisionLimits::new(64 * 1024, 64 * 1024, Duration::from_secs(240)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(output.termination, SupervisedTermination::Natural);
    assert_eq!(
        output.process,
        NativeProcessTermination::Exit { exit_code: 0 }
    );
    output.stdout
}

pub(super) fn run(fixture: &InstalledFixture, env: &Environment, phase: &str, targets: &[Target]) {
    run_matrix(fixture, env, phase, targets, None);
}

pub(super) fn run_matrix(
    fixture: &InstalledFixture,
    env: &Environment,
    phase: &str,
    targets: &[Target],
    strong: Option<&fixtures::Strong>,
) {
    let table: String = targets
        .iter()
        .map(|target| format!("{}\t{}\t{}\n", target.name, target.address, target.port))
        .collect();
    pod_exec(
        fixture,
        &env.pod,
        &["mkdir", "-p", "/workspace/.k15", "/workspace/.codex"],
        Vec::new(),
        true,
    );
    let hook_config = if strong.is_some() {
        HOOK_CONFIG.replace("timeout = 120", "timeout = 180")
    } else {
        HOOK_CONFIG.into()
    };
    for (path, bytes) in [
        (SCRIPT, PROBE.as_bytes()),
        ("/workspace/.k15/targets", table.as_bytes()),
        ("/workspace/.k15/phase", phase.as_bytes()),
        ("/workspace/.codex/config.toml", hook_config.as_bytes()),
    ] {
        write(fixture, env, path, bytes);
    }
    if let Some(strong) = strong {
        write(
            fixture,
            env,
            "/workspace/.k15/strong",
            strong.parameters(fixture).as_bytes(),
        );
        write(fixture, env, "/workspace/.k15/ca.pem", strong.ca.as_bytes());
    }
    let expected_digest = Digest::of_bytes(PROBE.as_bytes());
    let roles: &[&str] = if strong.is_some() {
        &["user", "owner", "hook", "codex"]
    } else {
        &["user", "sudo", "owner", "hook", "codex"]
    };
    for role in roles {
        let path = format!("/workspace/.k15/{phase}-{role}.result");
        pod_exec(
            fixture,
            &env.pod,
            &["test", "!", "-e", &path],
            Vec::new(),
            true,
        );
    }
    for (role, prefix) in [("user", ""), ("sudo", "sudo -n ")] {
        if strong.is_some() && role == "sudo" {
            continue;
        }
        command(
            "ssh",
            &[
                "-T",
                "-oBatchMode=yes",
                &env.alias,
                &format!("{prefix}/bin/bash {SCRIPT} {role}"),
            ],
            true,
        );
    }
    let provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    if strong.is_some() {
        retained_exec(&provider, env, &["/bin/bash", SCRIPT, "owner"]);
    } else {
        exec(&env.project, &["/bin/bash", SCRIPT, "owner"], true);
    }
    let host_workspace = std::env::current_dir().unwrap();
    let source_path = if cfg!(windows) {
        host_workspace
            .join(".codex")
            .join("config.toml")
            .to_str()
            .unwrap()
            .to_owned()
    } else {
        "/workspace/.codex/config.toml".to_owned()
    };
    let tunnel = crate::RemoteTunnel::start(
        provider,
        env.current.resources.clone(),
        env.current.process.clone(),
        host_workspace,
    )
    .unwrap();
    let mut client = controller_loss::Client::connect(&tunnel, "");
    let listed = client.request("hooks/list", json!({"cwds":["/workspace"]}));
    let entry = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["cwd"] == "/workspace")
        .unwrap();
    assert!(entry["errors"].as_array().unwrap().is_empty());
    let hooks: Vec<_> = entry["hooks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|hook| {
            hook["source"] == "project"
                && hook["sourcePath"] == source_path
                && hook["eventName"] == "sessionStart"
                && hook["command"] == HOOK
                && hook["matcher"] == "startup"
                && hook["isManaged"] == false
                && hook["enabled"] == true
        })
        .collect();
    assert_eq!(hooks.len(), 1);
    let key = hooks[0]["key"].as_str().unwrap();
    let hash = hooks[0]["currentHash"].as_str().unwrap();
    client.request("config/batchWrite", json!({"edits":[{"keyPath":"hooks.state","value":{(key):{"trusted_hash":hash}},"mergeStrategy":"upsert"}],"reloadUserConfig":true}));
    let trusted = client.request("hooks/list", json!({"cwds":["/workspace"]}));
    assert!(
        trusted["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["cwd"] == "/workspace")
            .flat_map(|entry| entry["hooks"].as_array().unwrap())
            .any(|hook| hook["key"] == key
                && hook["currentHash"] == hash
                && hook["trustStatus"] == "trusted")
    );
    let started = client.request(
        "thread/start",
        json!({"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
    );
    let thread = started["thread"]["id"].as_str().unwrap().to_owned();
    client.thread = thread.clone();
    let invocation = format!("/bin/bash {SCRIPT} codex");
    let turn = client.turn(&thread, &format!("Run exactly `{invocation}` using your command execution tool. Do not edit any files or run other commands. Report success only if it exits zero."));
    client.finish(&turn, "completed");
    let history = client.request(
        "thread/read",
        json!({"threadId":thread,"includeTurns":true}),
    );
    let turns = history["thread"]["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 1);
    assert!(turns[0]["id"] == turn);
    assert!(turns[0]["items"].as_array().unwrap().iter().any(|item| {
        item["type"] == "commandExecution"
            && item["command"]
                .as_str()
                .is_some_and(|command| command.contains(&invocation))
            && item["exitCode"] == 0
            && item["status"] == "completed"
    }));
    assert!(client.observed_hooks.iter().any(|event| {
        let params = &event["params"];
        let run = &params["run"];
        params["threadId"] == thread
            && params["turnId"] == turn
            && run["eventName"] == "sessionStart"
            && run["handlerType"] == "command"
            && run["source"] == "project"
            && run["sourcePath"] == source_path
            && run["status"] == "completed"
    }));
    for role in roles {
        let uid = if *role == "sudo" { 0 } else { 1000 };
        let expected = format!("{phase}\t{role}\t{uid}\n")
            + &targets
                .iter()
                .map(|target| format!("{}:denied\n", target.name))
                .collect::<String>();
        let path = format!("/workspace/.k15/{phase}-{role}.result");
        let mut argv = if strong.is_some() {
            vec![]
        } else {
            vec!["sudo", "-n"]
        };
        argv.extend(["cat", &path]);
        let actual = pod_exec(fixture, &env.pod, &argv, Vec::new(), true);
        assert!(actual == expected.as_bytes(), "K15 actor result differs");
        if strong.is_some() {
            let path = format!("/workspace/.k15/{phase}-{role}.strong-result");
            let result = pod_exec(fixture, &env.pod, &["cat", &path], Vec::new(), true);
            assert_eq!(
                std::str::from_utf8(&result).unwrap(),
                fixtures::Strong::expected(phase)
            );
        }
    }
    if strong.is_some() {
        pod_exec(
            fixture,
            &env.pod,
            &[
                "/bin/bash",
                "-c",
                "set -eu; test $(find /workspace/.k15 -type f ! -name '*.result' ! -name '*.strong-result' -exec wc -c {} + | tail -1 | awk '{print $1}') -le 32768; test $(find /workspace/.k15 -type f \\( -name '*.result' -o -name '*.strong-result' \\) -exec wc -c {} + | tail -1 | awk '{print $1}') -le 65536",
            ],
            Vec::new(),
            true,
        );
    }
    let observed = pod_exec(fixture, &env.pod, &["cat", SCRIPT], Vec::new(), true);
    assert!(Digest::of_bytes(&observed) == expected_digest);
}

fn hub_admin(fixture: &InstalledFixture, action: &str, body: Value) -> HubAdminResponse {
    let reply = fixture
        .client
        .exchange_hub_admin(
            &fixture.deployment,
            action,
            zeroize::Zeroizing::new(serde_json::to_vec(&body).unwrap()),
            CancellationToken::default(),
        )
        .unwrap();
    let response: HubAdminResponse = serde_json::from_slice(&reply.stdout).unwrap();
    assert_eq!(reply.exit_code, Some(i32::from(!response.ok)));
    response
}

fn hub_command(
    fixture: &InstalledFixture,
    env: &Environment,
    direct: bool,
) -> (PodSelection, Vec<String>) {
    let client = &fixture.client;
    let response = hub_admin(
        fixture,
        "get-environment",
        json!({"environmentId":env.environment}),
    );
    assert!(response.ok);
    let Some(HubAdminResult::EnvironmentRoute { route: Some(route) }) = response.result else {
        panic!("K15 Hub route unavailable");
    };
    assert!(
        route.project_id.as_str() == env.project.as_str()
            && route.environment_id.as_str() == env.environment.as_str()
    );
    assert_eq!(
        route.environment_generation, env.current.environment_generation,
        "Hub route retained an obsolete environment generation"
    );
    assert!(
        route.app_server_instance_id.as_str()
            == env.current.process.app_server_instance_id.as_str(),
        "Hub route selected a different app-server instance"
    );
    let hub = client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.system_namespace,
            &ObjectName::new("hub-0").unwrap(),
            &ObjectName::new("hub").unwrap(),
        )
        .unwrap();
    let directory = format!(
        "/var/lib/spacesuit/secrets/environment-ssh/{}",
        route.session.credential_ref
    );
    let destination = if direct {
        env.address.as_str()
    } else {
        route.session.host.as_str()
    };
    let mut argv: Vec<String> = [
        "/usr/bin/ssh",
        "-T",
        "-F",
        "/dev/null",
        "-S",
        "none",
        "-oBatchMode=yes",
        "-oIdentitiesOnly=yes",
        "-oIdentityAgent=none",
        "-oStrictHostKeyChecking=yes",
        "-oGlobalKnownHostsFile=/dev/null",
        "-oUpdateHostKeys=no",
        "-oClearAllForwardings=yes",
        "-oForwardAgent=no",
        "-oForwardX11=no",
        "-oPermitLocalCommand=no",
        "-oRequestTTY=no",
        "-oConnectTimeout=10",
    ]
    .map(str::to_owned)
    .to_vec();
    argv.extend([
        "-p".into(),
        route.session.port.to_string(),
        "-i".into(),
        format!("{directory}/id_ed25519"),
        format!("-oUserKnownHostsFile={directory}/known_hosts"),
        format!(
            "-oHostKeyAlias=[{}]:{}",
            route.session.host, route.session.port
        ),
        format!("{}@{destination}", route.session.user),
    ]);
    (hub, argv)
}

fn hub_exit(stream: &mut KubernetesStream, deadline: Instant, success: bool) -> Vec<u8> {
    let mut stderr = Vec::new();
    stream
        .take_stderr()
        .unwrap()
        .take(4097)
        .read_to_end(&mut stderr)
        .unwrap();
    assert!(
        stderr.len() <= 4096,
        "Hub SSH diagnostic exceeded its bound"
    );
    loop {
        if let Some(exit) = stream.try_wait().unwrap() {
            assert!(exit.exit_code.is_some_and(|code| (code == 0) == success));
            return stderr;
        }
        assert!(Instant::now() < deadline, "K15 Hub SSH did not close");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn hub_handshake(
    fixture: &InstalledFixture,
    env: &Environment,
    hub: &PodSelection,
    argv: &[String],
    observed: &Environment,
) {
    let client = &fixture.client;
    client.check_pod(&fixture.deployment, &env.pod).unwrap();
    let mut stream = client
        .exec_stream(&fixture.deployment, hub, argv, true, false)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    stream.set_deadline(deadline).unwrap();
    let identity = |environment: &Environment| {
        serde_json::from_value(json!({
            "projectId": environment.project,
            "environmentId": environment.environment,
            "appServerId": environment.current.process.app_server_instance_id,
            "environmentGeneration": environment.current.environment_generation,
        }))
        .unwrap()
    };
    let mut session = EnvironmentSession::connect(
        stream.take_stdout().unwrap(),
        stream.take_stdin().unwrap(),
        identity(observed),
    )
    .unwrap_or_else(|_| panic!("K15 Hub authenticated handshake failed"));
    assert!(session.connection_generation() > 0);
    assert_eq!(
        session.identity(),
        &identity(env),
        "client observations changed the authenticated endpoint"
    );
    if observed.environment != env.environment {
        let owned = unique_id("k15-session-target").unwrap();
        let path = session.prepare_result_drop(owned.as_str()).unwrap();
        pod_exec(fixture, &env.pod, &["test", "-d", &path], Vec::new(), true);
        pod_exec(
            fixture,
            &observed.pod,
            &["test", "!", "-e", &path],
            Vec::new(),
            true,
        );
        session.remove_result_drop(owned.as_str()).unwrap();
        pod_exec(
            fixture,
            &env.pod,
            &["test", "!", "-e", &path],
            Vec::new(),
            true,
        );
        eprintln!(
            "K29 differing client observations kept the authenticated destination; owned operation isolated and removed"
        );
    }
    drop(session);
    let _ = hub_exit(&mut stream, deadline, true);
    client.check_pod(&fixture.deployment, hub).unwrap();
    client.check_pod(&fixture.deployment, &env.pod).unwrap();
}

pub(super) fn hub_ssh(fixture: &InstalledFixture, env: &Environment, direct: bool) {
    let (hub, argv) = hub_command(fixture, env, direct);
    hub_handshake(fixture, env, &hub, &argv, env);
}

pub(super) fn default_off(fixture: &InstalledFixture, env: &Environment, peer: &Environment) {
    use spacesuit_collaboration_protocol::payload;
    assert!(env.environment != peer.environment);
    let routes = || {
        [env, peer].map(|target| {
            let response = hub_admin(
                fixture,
                "get-environment",
                json!({"environmentId":target.environment}),
            );
            assert!(response.ok);
            let Some(HubAdminResult::EnvironmentRoute { route: Some(route) }) = response.result
            else {
                panic!("K29 environment route unavailable");
            };
            route
        })
    };
    let routing_before = routes();
    // register_radio_project omits collaboration; ordinary Radio remains enabled.
    let observe = || {
        hub_admin(
            fixture,
            "get-collaboration",
            json!({"projectId":env.project}),
        )
    };
    let before = observe();
    assert!(
        before.ok
            && before.error.is_none()
            && matches!(
                before.result,
                Some(HubAdminResult::Collaboration {
                    radio_enabled: true,
                    generation: 0,
                    enabled: false,
                    ready_environments: 0,
                    cleanup_pending: 0,
                    pending_files: 0,
                    binding_ready: false,
                    setup_phase: None,
                    reconciliation_pending: false,
                    reconciliation_pages: 0,
                    failure: None,
                    unsupported_retained_state: false,
                    worker_running: false,
                })
            )
    );
    // Valid descriptor metadata reaches the disabled gate; no payload is deployed.
    let descriptor = payload::Descriptor {
        version: payload::VERSION,
        release: "a".repeat(64),
        target: payload::Target {
            architecture: payload::Architecture::X86_64,
            artifacts: [
                (payload::WORKER_NAME, 0o500),
                (payload::COMMAND_NAME, 0o555),
                (payload::SKILL_NAME, 0o444),
            ]
            .map(|(name, mode)| payload::Artifact {
                name: name.into(),
                sha256: "b".repeat(64),
                bytes: 1,
                mode,
            })
            .into(),
        },
    };
    descriptor.validate().unwrap();
    let denied = hub_admin(
        fixture,
        "register-collaboration-environment",
        json!({
            "projectId":env.project, "environmentId":env.environment,
            "environmentGeneration":env.current.environment_generation, "configurationGeneration":1,
            "descriptor":descriptor, "ready":true, "cleanupPending":false
        }),
    );
    assert!(
        !denied.ok
            && denied.result.is_none()
            && denied.error.is_some_and(|error| error.code == "RAD_STATE"
                && error.message == "collaboration is not configured")
    );
    assert!(
        observe() == before,
        "disabled registration changed collaboration state"
    );
    let (hub, argv) = hub_command(fixture, env, false);
    for expected in [env, peer, env] {
        hub_handshake(fixture, env, &hub, &argv, expected);
    }
    pod_exec(
        fixture,
        &hub,
        &[
            "/bin/sh",
            "-c",
            "set -eu; test ! -e /var/lib/spacesuit/state/collaboration; for process in /proc/[0-9]*/exe; do case \"$(readlink \"$process\" 2>/dev/null || true)\" in */spacesuit-collaboration-worker*) exit 1;; esac; done",
        ],
        Vec::new(),
        true,
    );
    for environment in [env, peer] {
        pod_exec(
            fixture,
            &environment.pod,
            &[
                "/bin/sh",
                "-c",
                "set -eu; test ! -e /opt/spacesuit/collaboration; test ! -e \"$CODEX_HOME/skills/spacesuit-collaboration\"; ! command -v spacesuit-collaborate",
            ],
            Vec::new(),
            true,
        );
    }
    assert!(
        observe() == before,
        "client observations changed collaboration state"
    );
    assert!(
        routes() == routing_before,
        "client observations changed routing"
    );
}

pub(super) fn hub_forward_denied(fixture: &InstalledFixture, env: &Environment) {
    let (hub, argv) = hub_command(fixture, env, false);
    hub_handshake(fixture, env, &hub, &argv, env);
    let mut forwarded = argv.clone();
    forwarded.insert(forwarded.len() - 1, "-W127.0.0.1:2222".into());
    let mut stream = fixture
        .client
        .exec_stream(&fixture.deployment, &hub, &forwarded, true, false)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    stream.set_deadline(deadline).unwrap();
    let stderr = hub_exit(&mut stream, deadline, false);
    let stderr = std::str::from_utf8(&stderr).unwrap();
    assert!(
        stderr.contains("administratively prohibited")
            && stderr.contains("stdio forwarding failed"),
        "Hub forwarding did not reach its administrative denial"
    );
    drop(stream);
    hub_handshake(fixture, env, &hub, &argv, env);
}
