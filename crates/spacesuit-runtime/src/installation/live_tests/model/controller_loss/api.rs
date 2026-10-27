//! Exact Pod partitions; the native owner keeps independent API access.
use super::*;
use spacesuit_core::host_control::{AdmissionObservation, AdmissionSnapshot, ObservationLoss};
use spacesuit_core::runtime_control::{FreshReceipt, RuntimeControllerReceipt};
use spacesuit_provider_kubernetes::PodSelection;
use zeroize::Zeroizing;

pub(in crate::installation::live_tests::model) struct Partition {
    controller: PodSelection,
    node: String,
    node_id: String,
    controller_pid: u32,
    namespace: String,
    directory: String,
    table: String,
    endpoint: (std::net::Ipv4Addr, u16),
    external_https: bool,
}

impl Partition {
    pub(super) fn prepare(fixture: &InstalledFixture) -> Self {
        let controller = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("controller-0").unwrap(),
                &ObjectName::new("controller").unwrap(),
            )
            .unwrap();
        Self::prepare_selected(controller, false)
    }

    pub(in crate::installation::live_tests::model) fn external_https(
        fixture: &InstalledFixture,
        selected: PodSelection,
    ) -> Self {
        fixture
            .client
            .check_pod(&fixture.deployment, &selected)
            .unwrap();
        Self::prepare_selected(selected, true)
    }

    fn prepare_selected(controller: PodSelection, external_https: bool) -> Self {
        let node = controller.node_name.clone();
        assert!(node.starts_with(&format!(
            "k3d-{}-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        let node_id = String::from_utf8(command(
            "docker",
            &[
                "--context",
                &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                "inspect",
                "--format",
                "{{.Id}}",
                &node,
            ],
            true,
        ))
        .unwrap();
        let mut fault = Self {
            controller,
            node,
            node_id: node_id.trim().into(),
            controller_pid: 0,
            namespace: String::new(),
            directory: String::new(),
            table: String::new(),
            endpoint: (std::net::Ipv4Addr::UNSPECIFIED, 0),
            external_https,
        };
        fault.controller_pid = fault.task_pid(&fault.controller.container_id);
        fault.namespace = String::from_utf8(fault.node(
            &[
                "stat",
                "-Lc",
                "%d:%i",
                &format!("/proc/{}/ns/net", fault.controller_pid),
            ],
            &[],
        ))
        .unwrap()
        .trim()
        .into();
        let service = kubectl(&["get", "service", "kubernetes", "-n", "default"]);
        fault.endpoint = (
            service["spec"]["clusterIP"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
            443,
        );
        if !external_https {
            let environment = String::from_utf8(fault.node(
                &[
                    "sh",
                    "-c",
                    r#"tr '\000' '\n' < "$1" | awk '/^KUBERNETES_SERVICE_(HOST|PORT)=/ { print }'"#,
                    "fixture",
                    &format!("/proc/{}/environ", fault.controller_pid),
                ],
                &[],
            ))
            .unwrap();
            let environment = environment
                .lines()
                .map(|line| line.split_once('=').unwrap())
                .collect::<BTreeMap<_, _>>();
            assert!(environment.len() == 2);
            fault.endpoint = (
                environment["KUBERNETES_SERVICE_HOST"].parse().unwrap(),
                environment["KUBERNETES_SERVICE_PORT"].parse().unwrap(),
            );
            assert!(service["spec"]["clusterIP"] == fault.endpoint.0.to_string());
        }
        assert!(
            service["spec"]["ports"]
                .as_array()
                .unwrap()
                .iter()
                .any(|port| port["port"] == fault.endpoint.1 && port["protocol"] == "TCP")
        );
        let mut nonce = [0_u8; 16];
        getrandom::getrandom(&mut nonce).unwrap();
        fault.table = format!("wp026_api_{}", &Digest::of_bytes(&nonce).as_str()[7..31]);
        fault.directory = format!("/run/{}", fault.table);
        // Last preparation effect: only a successfully created directory is owned.
        fault.node(&["mkdir", &fault.directory], &[]);
        fault
    }

    fn node(&self, argv: &[&str], input: &[u8]) -> Vec<u8> {
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        let observed = command(
            "docker",
            &[
                "--context",
                &context,
                "inspect",
                "--format",
                "{{.Id}}",
                &self.node,
            ],
            true,
        );
        assert!(
            observed == format!("{}\n", self.node_id).as_bytes(),
            "fixture node replaced"
        );
        let mut args = vec!["--context", &context, "exec", "-i", &self.node_id];
        args.extend_from_slice(argv);
        command_with_input(
            "docker",
            &args,
            true,
            zeroize::Zeroizing::new(input.to_vec()),
        )
    }

    fn task_pid(&self, container: &str) -> u32 {
        String::from_utf8(self.node(
            &[
                "ctr",
                "--address",
                "/run/k3s/containerd/containerd.sock",
                "--namespace",
                "k8s.io",
                "tasks",
                "list",
            ],
            &[],
        ))
        .unwrap()
        .lines()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next() != container.strip_prefix("containerd://") {
                return None;
            }
            let pid = fields.next().unwrap().parse().unwrap();
            assert!(fields.next() == Some("RUNNING"), "owned task stopped");
            Some(pid)
        })
        .expect("exact installed container task")
    }

    fn nft(&self, fixture: &InstalledFixture, args: &[&str], input: &[u8]) -> Vec<u8> {
        let pin = format!("{}/net", self.directory);
        assert!(
            self.node(&["stat", "-Lc", "%d:%i", &pin], &[])
                == format!("{}\n", self.namespace).as_bytes(),
            "pinned namespace changed"
        );
        let engine = fixture
            .client
            .network_engine_on_node(&fixture.deployment, &self.node)
            .unwrap();
        let engine_pid = self.task_pid(&engine.container_id).to_string();
        let namespace = format!("--net={pin}");
        // Hold the selected engine's tool directory across task exit. Recheck
        // its exact running task after opening, before borrowing any executable.
        let mut argv = vec![
            "sh",
            "-c",
            r#"set -eu
case $(uname -m) in x86_64) SPACESUIT_FIXTURE_LOADER=ld-linux-x86-64.so.2;; aarch64) SPACESUIT_FIXTURE_LOADER=ld-linux-aarch64.so.1;; *) exit 1;; esac
export SPACESUIT_FIXTURE_LOADER
exec 8<"/proc/$1/root/usr"
ctr --address /run/k3s/containerd/containerd.sock --namespace k8s.io tasks list | awk -v task="$2" -v pid="$1" '$1 == task && $2 == pid && $3 == "RUNNING" { found=1 } END { exit !found }'
namespace="$3"
shift 3
exec nsenter "$namespace" /proc/self/fd/8/lib/${SPACESUIT_FIXTURE_LOADER:?} --library-path /proc/self/fd/8/lib /proc/self/fd/8/bin/nft "$@""#,
            "fixture",
            &engine_pid,
            engine.container_id.strip_prefix("containerd://").unwrap(),
            &namespace,
        ];
        argv.extend_from_slice(args);
        self.node(&argv, input)
    }

    pub(in crate::installation::live_tests::model) fn block(&self, fixture: &InstalledFixture) {
        // Open the original namespace before binding it; cleanup never targets
        // a replacement Pod or a recycled process identifier.
        self.node(&["sh", "-c", "set -eu; exec 9<\"/proc/$1/ns/net\"; test \"$(stat -Lc '%d:%i' /proc/self/fd/9)\" = \"$2\"; touch \"$3/net\"; mount --bind /proc/self/fd/9 \"$3/net\"", "fixture",
            &self.controller_pid.to_string(), &self.namespace, &self.directory], &[]);
        self.controller_unchanged(fixture);
        assert!(
            self.task_pid(&self.controller.container_id) == self.controller_pid,
            "Controller task changed before API partition"
        );
        let rules = if self.external_https {
            // This Pod is the sole fault boundary. The Controller keeps its API
            // connection; the environment keeps its local managed-control route.
            format!(
                "add table inet {0}\nadd chain inet {0} out {{ type filter hook output priority -150; policy accept; }}\nadd rule inet {0} out ip daddr != {1} tcp dport 443 counter reject with tcp reset\nadd rule inet {0} out meta nfproto ipv6 tcp dport 443 counter reject with tcp reset\n",
                self.table, self.endpoint.0
            )
        } else {
            format!(
                "add table inet {0}\nadd chain inet {0} out {{ type filter hook output priority -150; policy accept; }}\nadd rule inet {0} out ip daddr {1} tcp dport {2} counter reject with tcp reset\n",
                self.table, self.endpoint.0, self.endpoint.1
            )
        };
        self.nft(fixture, &["-f", "-"], rules.as_bytes());
    }

    pub(in crate::installation::live_tests::model) fn controller_unchanged(
        &self,
        fixture: &InstalledFixture,
    ) {
        fixture
            .client
            .check_pod(&fixture.deployment, &self.controller)
            .unwrap();
    }

    pub(in crate::installation::live_tests::model) fn check(&self, fixture: &InstalledFixture) {
        assert!(
            self.traffic_observed(fixture),
            "API partition matched no traffic"
        );
    }

    pub(in crate::installation::live_tests::model) fn traffic_observed(
        &self,
        fixture: &InstalledFixture,
    ) -> bool {
        self.controller_unchanged(fixture);
        let observed: Value = serde_json::from_slice(&self.nft(
            fixture,
            &["-j", "list", "table", "inet", &self.table],
            &[],
        ))
        .unwrap();
        observed["nftables"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|entry| entry.pointer("/rule/expr").and_then(Value::as_array))
            .flatten()
            .any(|expression| {
                expression
                    .pointer("/counter/packets")
                    .and_then(Value::as_u64)
                    .is_some_and(|packets| packets > 0)
            })
    }

    pub(in crate::installation::live_tests::model) fn restore(&self, fixture: &InstalledFixture) {
        let pin = format!("{}/net", self.directory);
        let mounted = self.node(&["sh", "-c", "if awk -v p=\"$1\" '$5 == p { found=1 } END { exit !found }' /proc/self/mountinfo; then printf mounted; fi", "fixture", &pin], &[]);
        if mounted == b"mounted" {
            let table_present = || {
                let tables: Value =
                    serde_json::from_slice(&self.nft(fixture, &["-j", "list", "tables"], &[]))
                        .unwrap();
                tables["nftables"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|entry| entry.pointer("/table/name") == Some(&json!(self.table)))
            };
            if table_present() {
                self.nft(fixture, &["delete", "table", "inet", &self.table], &[]);
            }
            assert!(!table_present(), "owned API partition remains installed");
            self.node(&["umount", &pin], &[]);
        }
        self.node(&["sh", "-c", "set -eu; if test -d \"$1\"; then test ! -L \"$1/net\"; rm -f \"$1/net\"; rmdir \"$1\"; fi; test ! -e \"$1\"", "fixture", &self.directory], &[]);
    }

    pub(in crate::installation::live_tests::model) fn report_cleanup_failure(&self) -> ! {
        panic!(
            "API partition restoration failed; owned installation retained for recovery: node {}, namespace pin {}/net, table {}",
            self.node_id, self.directory, self.table
        );
    }
}

pub(in crate::installation::live_tests::model) fn inspect(
    administration: &crate::KubernetesControllerAdministration,
    project: &Id,
    environment: &Id,
) -> AdmissionSnapshot {
    let ControllerAdminResponse::EnvironmentInspection { admission, .. } = administration
        .controller_admin(&ControllerAdminRequest::InspectEnvironment {
            project_id: project.clone(),
            environment_id: environment.clone(),
        })
        .unwrap()
    else {
        panic!("installed admission inspection unavailable")
    };
    *admission.expect("installed boot has no retained admission")
}

pub(super) fn degraded(
    administration: &crate::KubernetesControllerAdministration,
    project: &Id,
    environment: &Id,
    before: &AdmissionSnapshot,
    cause: ObservationLoss,
) -> AdmissionSnapshot {
    let observed = wait_for_observation(
        administration,
        project,
        environment,
        before,
        AdmissionObservation::Degraded(cause),
    );
    let timestamps_match = if before.observation == AdmissionObservation::Healthy {
        // Healthy read-back may advance verification until the partition starts.
        let verified = observed.verified_at.parse::<jiff::Timestamp>().unwrap();
        before.verified_at.parse::<jiff::Timestamp>().unwrap() <= verified
            && verified <= observed.observed_at.parse::<jiff::Timestamp>().unwrap()
    } else {
        observed.verified_at == before.verified_at && observed.observed_at == before.observed_at
    };
    assert!(
        timestamps_match,
        "observation loss changed historical admission"
    );
    observed
}

pub(super) fn wait_for_observation(
    administration: &crate::KubernetesControllerAdministration,
    project: &Id,
    environment: &Id,
    before: &AdmissionSnapshot,
    expected: AdmissionObservation,
) -> AdmissionSnapshot {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let observed = inspect(administration, project, environment);
        assert!(
            observed.binding == before.binding && observed.context == before.context,
            "observation transition changed admission binding"
        );
        if observed.observation == expected {
            return observed;
        }
        assert!(
            observed.observation == before.observation && Instant::now() < deadline,
            "observation did not reach its expected state"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn phase_diagnostic(line: &str) -> bool {
    let fields: Vec<_> = line.split(' ').collect();
    let digest = |field: &str, key| {
        field
            .strip_prefix(key)
            .is_some_and(|value| Digest::try_from(value.to_owned()).is_ok())
    };
    match fields.as_slice() {
        ["spacesuit-phase", operation, phase, start, duration] => {
            digest(operation, "operation=")
                && phase.strip_prefix("phase=").is_some_and(|value| {
                    !value.is_empty()
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || b".-".contains(&byte))
                })
                && start
                    .strip_prefix("start_us=")
                    .and_then(|value| value.parse::<u128>().ok())
                    .zip(
                        duration
                            .strip_prefix("duration_us=")
                            .and_then(|value| value.parse::<u128>().ok()),
                    )
                    .and_then(|(start, duration)| start.checked_add(duration))
                    .is_some()
        }
        ["spacesuit-phase-link", parent, operation] => {
            digest(parent, "parent=") && digest(operation, "operation=")
        }
        _ => false,
    }
}

#[test]
fn public_status_recognizes_only_valid_phase_metadata() {
    let digest = Digest::of_text("status-operation");
    let phase = format!(
        "spacesuit-phase operation={digest} phase=native.controller-selection start_us=12 duration_us=34"
    );
    assert!(phase_diagnostic(&phase));
    assert!(phase_diagnostic(&format!(
        "spacesuit-phase-link parent={digest} operation={digest}"
    )));
    for invalid in [
        phase.replace(digest.as_str(), "private-value"),
        phase.replace("native.controller-selection", "/private/path"),
        phase.replace("duration_us=34", "duration_us=unknown"),
        format!("{phase} extra=value"),
        r#"{"schema":"spacesuit.machine/v1"}"#.into(),
    ] {
        assert!(!phase_diagnostic(&invalid));
    }
}

pub(super) fn public_status(
    project: &Id,
    environment: &Id,
    before: &AdmissionSnapshot,
    cause: Option<ObservationLoss>,
) {
    use spacesuit_core::operations::{EnvironmentCompatibilityReport, SchemaSupport};
    let output = fixture_command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "status",
            "--deep",
            "--project",
            project.as_str(),
            "--environment",
            environment.as_str(),
            "--format",
            "json",
        ],
    )
    .run_supervised_secret(
        zeroize::Zeroizing::default(),
        SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(300)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap();
    assert!(
        output.termination == SupervisedTermination::Natural
            && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        "public status failed; private output omitted"
    );
    let report: EnvironmentCompatibilityReport = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("invalid public compatibility report; private output omitted"));
    assert!(
        report.validate(&SchemaSupport::current()).is_ok()
            && report.project_id == *project
            && report.environment_id == *environment
            && report.plan_fingerprint.as_ref() == Some(&before.context.plan_fingerprint),
        "public compatibility report changed selection or plan"
    );
    // These public producer types are Serialize-only. Inspect their wire fields
    // directly instead of calling their production constructors for expectations.
    assert_eq!(
        report
            .backend
            .as_ref()
            .map(|backend| backend.provider.as_str()),
        if cause.is_some() {
            None
        } else {
            Some("kubernetes")
        }
    );
    let stderr = std::str::from_utf8(&output.stderr)
        .unwrap_or_else(|_| panic!("invalid public diagnostics; private output omitted"));
    let mut notices = 0;
    let mut envelope = None;
    for line in stderr.lines().filter(|line| !line.is_empty()) {
        if line == KUBERNETES_ENGINE_LIMITATION {
            notices += 1;
        } else if phase_diagnostic(line) {
            continue;
        } else {
            assert!(envelope.is_none(), "duplicate public enforcement envelope");
            envelope = Some(serde_json::from_str::<Value>(line).unwrap_or_else(|_| {
                panic!("invalid public machine envelope; private output omitted")
            }));
        }
    }
    assert_eq!(notices, usize::from(cause.is_none()));
    let envelope = envelope.expect("public enforcement envelope missing");
    assert!(
        envelope["schema"] == "spacesuit.machine/v1"
            && envelope["payload"]["kind"] == "enforcement-state"
            && envelope["operationId"]
                .as_str()
                .is_some_and(|value| Id::new(value).is_ok()),
        "public enforcement envelope contract changed"
    );
    let state = &envelope["payload"]["enforcement"];
    assert!(state["planFingerprint"] == before.context.plan_fingerprint.as_str());
    if let Some(cause) = cause {
        assert!(
            state["state"] == "degraded"
                && state["provider"] == "kubernetes"
                && state["environmentId"] == environment.as_str()
                && state["cause"]
                    == match cause {
                        ObservationLoss::ApiUnavailable => "api-unavailable",
                        ObservationLoss::EngineUnavailable => "engine-unavailable",
                        ObservationLoss::PolicyServicesUnavailable => "policy-services-unavailable",
                        _ => unreachable!(),
                    }
                && state["continuationBasis"] == "previously-admitted-kernel-policy"
                && state["gates"]
                    == json!({"starts":"closed","attachments":"same-admitted-boot","credentials":"closed"})
                && state["lastVerifiedAdmission"] == serde_json::to_value(&before.binding).unwrap()
                && state.get("currentDenialProof").is_none()
                && state.get("recoveryVerification").is_none(),
            "public status overclaimed observation-loss authority or proof"
        );
        let origins = state["origins"]
            .as_array()
            .expect("public origin observations");
        assert!(
            !origins.is_empty() && origins.iter().all(|origin| origin["state"] == "unverified"),
            "public status promoted historical admission to live origin proof"
        );
    } else {
        assert!(
            state["state"] == "healthy"
                && state["gates"]
                    == json!({"starts":"open","attachments":"open","credentials":"open"})
                && state.get("currentDenialProof").is_some()
                && state["recoveryVerification"]["verdict"] == "passed"
                && state["recoveryVerification"]["unchangedPlan"] == true,
            "public status did not restore healthy admission"
        );
    }
}

type Request = ControllerAdminRequest<KubernetesResourceSet>;

pub(super) fn authentication_request(
    fixture: &InstalledFixture,
    administration: &crate::KubernetesControllerAdministration,
    prepared: &crate::PreparedProject,
    project: &Id,
    environment: &Id,
) -> Request {
    use spacesuit_core::{
        projections::{AuthenticationSnapshot, SecretBytes},
        runtime_control::*,
    };
    let ControllerAdminResponse::Inventory { environments, .. } = administration
        .controller_admin(&Request::Inventory)
        .unwrap()
    else {
        panic!("installed inventory unavailable")
    };
    let selected = environments
        .iter()
        .find(|entry| entry.environment.environment_id == *environment)
        .unwrap();
    let (projection, plan, claim, path, _, _, _, secret) =
        prepared.authentication.clone().unwrap().into_parts();
    let mut bytes = secret.into_zeroizing();
    bytes.push(b'\n'); // Valid, different delivered bytes; the actual credential remains unchanged.
    let authentication = AuthenticationSnapshot::new(
        projection.to_string(),
        plan,
        claim,
        path,
        selected.authentication_source_version.clone(),
        SecretBytes::new_zeroizing(bytes).unwrap(),
    )
    .unwrap();
    let mut changed = prepared.clone();
    changed.authentication = Some(authentication.clone());
    changed
        .validate(&fixture.runtime.runtime_id, &fixture.runtime.target)
        .unwrap();
    let request = RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
        operation: RuntimeControllerOperation::RefreshAuthentication,
        runtime_id: fixture.runtime.runtime_id.clone(),
        project_id: Some(project.clone()),
        environment_id: environment.clone(),
        profile_generation: Some(selected.environment.profile_generation),
        expected_environment_generation: Some(selected.environment.environment_generation),
        creation_idempotency_key: None,
        idempotency_key: Id::new("observation-loss-authentication").unwrap(),
        retain_state: None,
    };
    request.validate().unwrap();
    Request::RefreshAuthentication {
        request,
        authentication: Some(authentication),
    }
}

pub(super) fn requests(
    fixture: &InstalledFixture,
    administration: &crate::KubernetesControllerAdministration,
    prepared: &crate::PreparedProject,
    project: &Id,
    environment: &Id,
) -> (Request, Request) {
    use spacesuit_core::environment::EnvironmentInstanceId;
    let authentication =
        authentication_request(fixture, administration, prepared, project, environment);
    let launch = crate::PreparedLaunch {
        project: prepared.clone(),
        environment_instance: EnvironmentInstanceId::new("observation-loss-new").unwrap(),
        idempotency_key: Id::new("observation-loss-launch").unwrap(),
        rebuild: false,
        cleanup: None,
        source_ref: None,
        desktop_public_key: Some(
            spacesuit_core::backend::normalize_ed25519_public_key(&exec(
                project,
                &["cat", "/spacesuit/keys/authorized_keys"],
                true,
            ))
            .unwrap(),
        ),
    };
    launch
        .validate(&fixture.runtime.runtime_id, &fixture.runtime.target)
        .unwrap();
    (
        authentication,
        Request::LaunchRegistered {
            observe_progress: false,
            wait_for_services: true,
            project_id: project.clone(),
            environment_instance: launch.environment_instance,
            idempotency_key: launch.idempotency_key,
            desktop_public_key: launch.desktop_public_key,
            prepared_input_reference: None,
        },
    )
}

pub(super) fn controller_absence_requests(
    fixture: &InstalledFixture,
    prepared: &crate::PreparedProject,
    authority: &(Request, Request),
) -> Vec<Request> {
    let Request::LaunchRegistered {
        desktop_public_key, ..
    } = &authority.1
    else {
        unreachable!()
    };
    let project = Id::new(prepared.configuration.project_id()).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let mut requests = vec![authority.0.clone(), authority.1.clone()];
    for (label, network, reasoning) in [
        ("plan", "default-allow", None),
        ("codex", "default-deny", Some("low")),
    ] {
        let mut configuration =
            super::super::model_project_configuration(fixture, &project, network);
        if let Some(reasoning) = reasoning {
            configuration["agents"]["codex"]["reasoning_effort"] = json!(reasoning);
        }
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&configuration).unwrap())
                .unwrap();
        // Prepare while healthy without publishing sources or registering the
        // alternative. The request itself is the attempted authority change.
        let (changed, _) = crate::native_kubernetes::prepare_project_with_image_resolver::<
            Box<dyn std::error::Error>,
        >(
            root,
            configuration,
            &fixture.runtime,
            false,
            |_, _architecture| {
                ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).map_err(Into::into)
            },
        )
        .unwrap();
        assert_ne!(changed.plan_fingerprint, prepared.plan_fingerprint);
        let launch = crate::PreparedLaunch {
            project: changed,
            environment_instance: Default::default(),
            idempotency_key: Id::new(format!("controller-absent-{label}")).unwrap(),
            rebuild: false,
            cleanup: None,
            source_ref: None,
            desktop_public_key: desktop_public_key.clone(),
        };
        launch
            .validate(&fixture.runtime.runtime_id, &fixture.runtime.target)
            .unwrap();
        requests.push(Request::LaunchPrepared {
            observe_progress: false,
            wait_for_services: true,
            launch: Box::new(launch),
        });
    }
    requests
}

pub(super) fn deny_without_controller(fixture: &InstalledFixture, requests: &[Request]) {
    for request in requests {
        let body = Zeroizing::new(serde_json::to_vec(request).unwrap());
        // The normal owner adapter can start a Controller. Address its serving
        // endpoint directly so absence remains the fault under test.
        assert!(
            fixture
                .client
                .exchange_controller_admin(&fixture.deployment, body, false, Default::default())
                .is_err(),
            "authority reached an absent Controller"
        );
    }
}

pub(super) fn refresh(
    administration: &crate::KubernetesControllerAdministration,
    authentication: &Request,
) -> RuntimeControllerReceipt {
    let Request::RefreshAuthentication { request, .. } = authentication else {
        unreachable!()
    };
    let ControllerAdminResponse::AuthenticationRefresh { receipt } =
        administration.controller_admin(authentication).unwrap()
    else {
        panic!("authentication request did not reach installed maintenance")
    };
    receipt.validate_for_request(request).unwrap();
    receipt
}

pub(super) fn deny_authority(
    administration: &crate::KubernetesControllerAdministration,
    (authentication, launch): &(Request, Request),
    cause: ObservationLoss,
) -> (RuntimeControllerReceipt, FreshReceipt) {
    use spacesuit_core::runtime_control::{
        FreshOutcome, RuntimeControllerErrorCode, RuntimeControllerOutcome,
    };
    let receipt = refresh(administration, authentication);
    assert_eq!(
        (receipt.outcome, receipt.error_code, receipt.retryable),
        (
            RuntimeControllerOutcome::Failed,
            Some(RuntimeControllerErrorCode::Runtime),
            Some(cause == ObservationLoss::ApiUnavailable),
        ),
        "credential refresh did not return the expected observation-loss refusal"
    );
    let authentication_receipt = receipt;
    // Fresh goes last: its uncertain reservation must not mask maintenance with a conflict.
    let ControllerAdminResponse::Launch {
        receipt: first,
        connection,
    } = administration.controller_admin(launch).unwrap()
    else {
        panic!("valid fresh request did not reach installed admission")
    };
    first.validate().unwrap();
    assert!(first.operation_id.is_some() && first.environment_id.is_some() && connection.is_none());
    // The full-ready exchange may already observe terminal refusal. API loss
    // cannot prove absence; denied engine exec leaves API observation intact.
    let (outcome, error) = match cause {
        ObservationLoss::ApiUnavailable => (
            FreshOutcome::Uncertain,
            RuntimeControllerErrorCode::Uncertain,
        ),
        ObservationLoss::EngineUnavailable => {
            (FreshOutcome::Failed, RuntimeControllerErrorCode::Runtime)
        }
        _ => unreachable!(),
    };
    let refused = |receipt: &FreshReceipt| {
        assert_eq!(
            (receipt.outcome, receipt.error_code, receipt.retryable),
            (outcome, Some(error), Some(true)),
            "fresh launch did not retain the expected observation-loss refusal"
        );
    };
    if first.outcome != FreshOutcome::Pending {
        refused(&first);
    }
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let ControllerAdminResponse::Launch {
            receipt,
            connection,
        } = administration
            .controller_admin(&Request::QueryLaunch {
                observe_progress: false,
                idempotency_key: first.idempotency_key.clone(),
            })
            .unwrap()
        else {
            panic!("original launch attempt unavailable")
        };
        receipt.validate().unwrap();
        assert!(
            receipt.idempotency_key == first.idempotency_key
                && receipt.operation_id == first.operation_id
                && receipt.environment_id == first.environment_id
                && connection.is_none(),
            "fresh attempt changed identity or obtained access"
        );
        if first.outcome != FreshOutcome::Pending {
            assert_eq!(receipt, first, "terminal launch refusal changed on query");
        }
        if receipt.outcome != FreshOutcome::Pending {
            refused(&receipt);
            return (authentication_receipt, receipt);
        }
        assert!(
            Instant::now() < deadline,
            "fresh loss attempt did not settle"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(super) fn unchanged_attempt(
    administration: &crate::KubernetesControllerAdministration,
    authentication: &Request,
    (authentication_before, before): &(RuntimeControllerReceipt, FreshReceipt),
) {
    assert!(
        refresh(administration, authentication) == *authentication_before,
        "restoration replayed credential delivery"
    );
    let ControllerAdminResponse::Launch {
        receipt,
        connection,
    } = administration
        .controller_admin(&Request::QueryLaunch {
            observe_progress: false,
            idempotency_key: before.idempotency_key.clone(),
        })
        .unwrap()
    else {
        panic!("original launch attempt unavailable after recovery")
    };
    assert!(
        receipt == *before && connection.is_none(),
        "restoration replayed a launch attempt"
    );
    // Public runtime removal below also resolves any API-loss reservation.
}
