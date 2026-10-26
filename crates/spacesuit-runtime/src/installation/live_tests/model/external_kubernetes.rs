//! TC-ACC-BACKEND-KUBERNETES-001 / K28: selected external API authority.
use super::*;
use spacesuit_core::network_control::IpAddress;
use std::{fs, path::PathBuf};
use zeroize::Zeroizing;

const NAMESPACE: &str = "k28-synthetic";

fn docker(arguments: &[&str]) -> String {
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend(arguments);
    String::from_utf8(command("docker", &args, true)).unwrap()
}

fn docker_object(arguments: &[&str]) -> Value {
    let objects: Value = serde_json::from_str(&docker(arguments)).unwrap();
    assert_eq!(objects.as_array().unwrap().len(), 1);
    objects[0].clone()
}

struct ExternalTarget {
    name: String,
    root: PathBuf,
    inventory: Value,
}

impl ExternalTarget {
    fn new() -> Self {
        let mut name = unique_id("wp026-k28-target").unwrap().to_string();
        name.truncate(32); // k3d's maximum cluster-name length.
        let root = std::env::temp_dir().join(&name);
        let directory = fs::DirBuilder::new();
        #[cfg(unix)]
        let directory = {
            use std::os::unix::fs::DirBuilderExt as _;
            let mut directory = directory;
            directory.mode(0o700);
            directory
        };
        directory.create(&root).unwrap();
        let target = Self {
            inventory: json!({"cluster":name,"root":root,"objects":[]}),
            name,
            root,
        };
        target.save();
        target
    }

    fn save(&self) {
        crate::project::write(&self.root.join("fixture.json"), &self.inventory).unwrap();
    }

    fn run(&self, program: &str, args: &[&str], input: Zeroizing<Vec<u8>>) -> Zeroizing<Vec<u8>> {
        let result = fixture_command(program, args)
            .env("DOCKER_CONTEXT", setting("SPACESUIT_K8S_DOCKER_CONTEXT"))
            .env("KUBECONFIG", self.root.join("admin.yaml"))
            .run_supervised_secret(
                input,
                SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(300)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
        assert!(
            result.termination == SupervisedTermination::Natural
                && result.process == (NativeProcessTermination::Exit { exit_code: 0 }),
            "external Kubernetes fixture command failed; private output was not retained"
        );
        Zeroizing::new(result.stdout)
    }

    fn kubectl(&self, arguments: &[&str], input: Zeroizing<Vec<u8>>) -> Zeroizing<Vec<u8>> {
        let config = self.root.join("admin.yaml");
        let context = format!("k3d-{}", self.name);
        let mut args = vec![
            "--kubeconfig",
            config.to_str().unwrap(),
            "--context",
            &context,
        ];
        args.extend(arguments);
        self.run("kubectl", &args, input)
    }

    fn get(&self, arguments: &[&str]) -> Value {
        let mut args = arguments.to_vec();
        args.extend(["--output", "json"]);
        serde_json::from_slice(&self.kubectl(&args, Zeroizing::default())).unwrap()
    }

    fn start(&mut self) {
        let nodes = node_observations(&[]);
        let servers: Vec<_> = nodes["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|node| {
                node["metadata"]["name"].as_str().filter(|name| {
                    name.starts_with(&format!("k3d-{}-", std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap())) && name.ends_with("-server-0")
                })
            })
            .collect();
        assert_eq!(servers.len(), 1);
        let hosting = docker_object(&["inspect", servers[0]]);
        let image = docker_object(&["image", "inspect", hosting["Image"].as_str().unwrap()]);
        let pin = image["RepoDigests"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .find(|pin| {
                pin.starts_with("rancher/k3s@sha256:")
                    || pin.starts_with("docker.io/rancher/k3s@sha256:")
            })
            .expect("the hosting K3s image must have its cached immutable pin");
        self.inventory["hostingServer"] = hosting["Id"].clone();
        self.inventory["image"] = hosting["Image"].clone();
        self.inventory["creationAttempted"] = json!(true);
        self.save();
        self.run(
            "k3d",
            &[
                "cluster",
                "create",
                &self.name,
                "--image",
                pin,
                "--servers=1",
                "--agents=0",
                "--servers-memory=2g",
                // The reference cell's Docker automatic subnet pool may be
                // exhausted. This target has its own nonoverlapping /24;
                // Docker refuses creation if that subnet is already occupied.
                "--subnet=10.238.28.0/24",
                "--api-port=127.0.0.1:random",
                "--no-lb",
                "--timeout=120s",
                "--kubeconfig-update-default=false",
                "--kubeconfig-switch-context=false",
                "--k3s-arg=--disable=traefik,servicelb,metrics-server@server:0",
            ],
            Zeroizing::default(),
        );
        let server = docker_object(&["inspect", &format!("k3d-{}-server-0", self.name)]);
        assert!(server["Config"]["Labels"]["k3d.cluster"] == self.name);
        assert!(server["Image"] == hosting["Image"]);
        let networks = server["NetworkSettings"]["Networks"].as_object().unwrap();
        assert_eq!(networks.len(), 1);
        let network = networks.values().next().unwrap()["NetworkID"].clone();
        assert!(
            !hosting["NetworkSettings"]["Networks"]
                .as_object()
                .unwrap()
                .values()
                .any(|entry| entry["NetworkID"] == network),
            "external target joined the protected hosting network"
        );
        let volumes: Vec<_> = server["Mounts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|mount| mount["Type"] == "volume")
            .map(|mount| docker_object(&["volume", "inspect", mount["Name"].as_str().unwrap()]))
            .collect();
        self.inventory["server"] = server["Id"].clone();
        self.inventory["network"] = network;
        self.inventory["volumes"] = json!(volumes);
        self.save();
        // k3d has no CPU flag; startup CPU is unqualified. Bound the exact new
        // node after creation and before product or model work.
        let id = server["Id"].as_str().unwrap();
        docker(&["update", "--cpus", "2", id]);
        let bounded = docker_object(&["inspect", id]);
        assert!(bounded["HostConfig"]["NanoCpus"] == 2_000_000_000u64);
        assert!(bounded["HostConfig"]["Memory"] == 2 * 1024 * 1024 * 1024u64);
        let config = self.run(
            "k3d",
            &["kubeconfig", "get", &self.name],
            Zeroizing::default(),
        );
        // OrbStack can leave k3d's random-port metadata at zero. Bind the
        // private kubeconfig to the port published by this exact owned server.
        let ports = server["NetworkSettings"]["Ports"]["6443/tcp"].as_array().unwrap();
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0]["HostIp"], "127.0.0.1");
        let port = ports[0]["HostPort"].as_str().unwrap().parse::<u16>().unwrap();
        assert_ne!(port, 0);
        let endpoint = format!("https://127.0.0.1:{port}");
        let mut parsed: Value = serde_yaml_ng::from_slice(&config).unwrap();
        assert_eq!(parsed["clusters"].as_array().unwrap().len(), 1);
        let returned = parsed["clusters"][0]["cluster"]["server"].as_str().unwrap();
        assert!(returned == endpoint || returned == "https://127.0.0.1:0");
        parsed["clusters"][0]["cluster"]["server"] = json!(endpoint);
        let config = Zeroizing::new(serde_json::to_vec(&parsed).unwrap());
        crate::runtime_control::write_new_file(&self.root.join("admin.yaml"), &config).unwrap();
        self.kubectl(
            &[
                "wait",
                "--for=condition=Ready",
                "node",
                "--all",
                "--timeout=120s",
            ],
            Zeroizing::default(),
        );
        let ready = self.get(&["get", "nodes"]);
        assert_eq!(ready["items"].as_array().unwrap().len(), 1);
        assert!(
            ready["items"][0]["status"]["nodeInfo"]["kubeletVersion"]
                == nodes["items"][0]["status"]["nodeInfo"]["kubeletVersion"]
        );
        self.prepare_scope();
    }

    fn prepare_scope(&mut self) {
        let namespace = self.get(&["create", "namespace", NAMESPACE]);
        self.inventory["namespaceUid"] = namespace["metadata"]["uid"].clone();
        self.save();
        let mut items = vec![
            json!({"apiVersion":"v1","kind":"ConfigMap","metadata":{"name":"allowed","namespace":NAMESPACE},"data":{"value":"before"}}),
            json!({"apiVersion":"v1","kind":"ConfigMap","metadata":{"name":"unrelated","namespace":NAMESPACE},"data":{"value":"canary"}}),
        ];
        for (name, verbs) in [
            ("writer", vec!["get", "patch", "update"]),
            ("reader", vec!["get"]),
        ] {
            items.extend([
                json!({"apiVersion":"v1","kind":"ServiceAccount","metadata":{"name":name,"namespace":NAMESPACE},"automountServiceAccountToken":false}),
                json!({"apiVersion":"rbac.authorization.k8s.io/v1","kind":"Role","metadata":{"name":name,"namespace":NAMESPACE},"rules":[{"apiGroups":[""],"resources":["configmaps"],"resourceNames":["allowed"],"verbs":verbs}]}),
                json!({"apiVersion":"rbac.authorization.k8s.io/v1","kind":"RoleBinding","metadata":{"name":name,"namespace":NAMESPACE},"roleRef":{"apiGroup":"rbac.authorization.k8s.io","kind":"Role","name":name},"subjects":[{"kind":"ServiceAccount","name":name,"namespace":NAMESPACE}]}),
            ]);
        }
        for item in items {
            let created: Value = serde_json::from_slice(&self.kubectl(
                &["create", "-f", "-", "--output", "json"],
                Zeroizing::new(serde_json::to_vec(&item).unwrap()),
            ))
            .unwrap();
            self.inventory["objects"].as_array_mut().unwrap().push(json!({
                "kind":created["kind"],"name":created["metadata"]["name"],"uid":created["metadata"]["uid"]
            }));
            self.save();
        }
        let admin: Value = serde_yaml_ng::from_slice(&Zeroizing::new(
            fs::read(self.root.join("admin.yaml")).unwrap(),
        ))
        .unwrap();
        assert_eq!(admin["clusters"].as_array().unwrap().len(), 1);
        let cluster = admin["clusters"][0]["cluster"].clone();
        assert!(
            cluster["server"]
                .as_str()
                .unwrap()
                .starts_with("https://127.0.0.1:")
        );
        assert!(cluster["certificate-authority-data"].as_str().is_some());
        assert!(cluster.get("insecure-skip-tls-verify").is_none());
        for name in ["writer", "reader"] {
            let token = self.kubectl(
                &[
                    "create",
                    "token",
                    name,
                    "--namespace",
                    NAMESPACE,
                    "--duration=1h",
                ],
                Zeroizing::default(),
            );
            let token = std::str::from_utf8(&token).unwrap().trim();
            let selected = json!({"apiVersion":"v1","kind":"Config","current-context":"k28-selected",
                "clusters":[{"name":"k28-target","cluster":cluster}],
                "contexts":[{"name":"k28-selected","context":{"cluster":"k28-target","user":name,"namespace":NAMESPACE}}],
                "users":[{"name":name,"user":{"token":token}}]});
            crate::project::write(&self.root.join(format!("{name}.json")), &selected).unwrap();
        }
    }

    fn cleanup(&self) {
        if let Some(id) = self.inventory["server"].as_str() {
            if let Some(uid) = self.inventory["namespaceUid"].as_str() {
                assert!(self.get(&["get", "namespace", NAMESPACE])["metadata"]["uid"] == uid);
                for owned in self.inventory["objects"].as_array().unwrap() {
                    let observed = self.get(&[
                        "get",
                        owned["kind"].as_str().unwrap(),
                        owned["name"].as_str().unwrap(),
                        "--namespace",
                        NAMESPACE,
                    ]);
                    assert!(
                        observed["metadata"]["uid"] == owned["uid"],
                        "target object ownership changed"
                    );
                }
            }
            let server = docker_object(&["inspect", id]);
            assert!(
                server["Config"]["Labels"]["k3d.cluster"] == self.name
                    && server["Image"] == self.inventory["image"]
            );
            let members = docker(&[
                "ps",
                "-aq",
                "--no-trunc",
                "--filter",
                &format!("label=k3d.cluster={}", self.name),
            ]);
            assert!(members.trim() == id);
            let network = self.inventory["network"].as_str().unwrap();
            let observed = docker_object(&["network", "inspect", network]);
            assert!(
                observed["Containers"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .all(|member| member == id)
            );
            for volume in self.inventory["volumes"].as_array().unwrap() {
                let current =
                    docker_object(&["volume", "inspect", volume["Name"].as_str().unwrap()]);
                assert!(
                    current["CreatedAt"] == volume["CreatedAt"]
                        && current["Mountpoint"] == volume["Mountpoint"]
                );
            }
            self.run(
                "k3d",
                &["cluster", "delete", &self.name],
                Zeroizing::default(),
            );
            let containers = docker(&["ps", "--all", "--quiet", "--no-trunc"]);
            assert!(!containers.lines().any(|item| item == id));
            let networks = docker(&["network", "ls", "--quiet", "--no-trunc"]);
            assert!(!networks.lines().any(|item| item == network));
            let volumes = docker(&["volume", "ls", "--quiet"]);
            for volume in self.inventory["volumes"].as_array().unwrap() {
                assert!(!volumes.lines().any(|item| item == volume["Name"]));
            }
            assert!(
                docker_object(&["inspect", self.inventory["hostingServer"].as_str().unwrap()])["State"]
                    ["Running"]
                    == true
            );
        } else {
            // A failed create may leave unrecorded resources, including volumes.
            assert!(
                self.inventory["creationAttempted"] != true,
                "target creation failed before identity capture; private fixture inventory retained"
            );
        }
        for name in ["admin.yaml", "writer.json", "reader.json", "fixture.json"] {
            let path = self.root.join(name);
            if path.exists() {
                fs::remove_file(path).unwrap();
            }
        }
        fs::remove_dir(&self.root).unwrap();
    }
}

// curl authenticates with the selected token through stdin, verifies the target
// CA and original loopback TLS name, and returns exact API status, not exit alone.
const BOUNDARIES: &str = r#"set -eu
config=$(kubectl config view --raw --output json)
printf '%s' "$config" | jq -e '.clusters|length==1' >/dev/null
printf '%s' "$config" | jq -e '.contexts|length==1' >/dev/null
printf '%s' "$config" | jq -e '.users|length==1' >/dev/null
printf '%s' "$config" | jq -e '.users[0].user|keys==["token"]' >/dev/null
printf '%s' "$config" | jq -e '.["current-context"]==.contexts[0].name and .contexts[0].context.cluster==.clusters[0].name and .contexts[0].context.user==.users[0].name and .contexts[0].context.namespace=="k28-synthetic"' >/dev/null
test "$(printf '%s' "$config" | jq -r '.users[0].name')" = "$1"
server=$(printf '%s' "$config" | jq -r '.clusters[0].cluster.server')
port=${server##*:}
test "$server" = "https://host.docker.internal:$port"
temporary=$(mktemp -d)
trap 'rm -f "$temporary/ca" "$temporary/body"; rmdir "$temporary"' EXIT
printf '%s' "$config" | jq -r '.clusters[0].cluster."certificate-authority-data"' | base64 -d > "$temporary/ca"
request() {
  printf '%s' "$config" | jq -r '"header = \"Authorization: Bearer " + .users[0].user.token + "\""' |
    curl --config - --silent --show-error --noproxy '*' --connect-timeout 3 --max-time 10 \
      --cacert "$temporary/ca" --connect-to "127.0.0.1:$port:host.docker.internal:$port" \
      --output "$temporary/body" --write-out '%{http_code}' --request "$1" \
      --header 'Content-Type: application/merge-patch+json' --data "$3" "https://127.0.0.1:$port$2"
}
allowed=/api/v1/namespaces/k28-synthetic/configmaps/allowed
test "$(request GET "$allowed" '')" = 200
jq -e --arg uid "$2" '.metadata.uid==$uid and .data.value=="codex-k28"' "$temporary/body" >/dev/null
for path in /api/v1/namespaces/k28-synthetic/configmaps/unrelated /api/v1/namespaces/default/configmaps/allowed /api/v1/nodes; do
  test "$(request GET "$path" '')" = 403
  jq -e '.kind=="Status" and .reason=="Forbidden" and .code==403' "$temporary/body" >/dev/null
done
path=/api/v1/namespaces/k28-synthetic/configmaps/unrelated
test "$1" != reader || path=$allowed
test "$(request PATCH "$path" '{"data":{"value":"forbidden"}}')" = 403
jq -e '.reason=="Forbidden" and .code==403' "$temporary/body" >/dev/null
test ! -e /var/run/secrets/kubernetes.io/serviceaccount/token
shift 2
for address do
  if status=$(curl --silent --insecure --noproxy '*' --connect-timeout 2 --max-time 3 \
    --output /dev/null --write-out '%{http_code}' "https://$address:6443/version" 2>/dev/null); then exit 1; fi
  test "$status" = 000
done
"#;

#[test]
#[ignore = "requires exclusive local k3d, cached pinned K3s, imported product pins, public CLI and selected Codex authentication"]
fn selected_external_kubernetes_access_preserves_scope_and_read_only_authority() {
    let store = OperationsStore::for_current_user().unwrap();
    let runtime_name = Id::new("wp026-k28").unwrap();
    assert!(load(&store, &runtime_name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&runtime_name)
            .unwrap()
            .is_none()
    );
    for user in ["writer", "reader"] {
        assert!(
            store
                .read_project_runtime(&Id::new(format!("wp026-k28-{user}")).unwrap())
                .unwrap()
                .is_none()
        );
    }
    let original_inventory = object_identities(&["get", "nodes,namespaces,pv"]);
    assert_profiles_removed(&original_inventory);
    let mut target = ExternalTarget::new();
    let mut installed = None;
    let mut installation_attempted = false;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        target.start();
        target.inventory["hostingRuntime"] = json!(runtime_name);
        target.save();
        installation_attempted = true;
        installed = Some(installed_fixture("wp026-k28", false));
        let fixture = installed.as_ref().unwrap();
        let allowed = target.get(&["get", "configmap", "allowed", "--namespace", NAMESPACE]);
        let canary = target.get(&["get", "configmap", "unrelated", "--namespace", NAMESPACE]);
        let uid = allowed["metadata"]["uid"].as_str().unwrap();
        // Hosting API is independently healthy; its protected endpoints must
        // remain unreachable from the workload even with selected external access.
        assert!(
            !node_observations(&[])["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let addresses: Vec<_> = fixture
            .deployment
            .network
            .api_endpoint_ips
            .iter()
            .map(|address| {
                let IpAddress::Ipv4 { address } = address else {
                    panic!("the frozen cell uses IPv4")
                };
                address.to_string()
            })
            .collect();
        assert!(!addresses.is_empty());
        for user in ["writer", "reader"] {
            let binding = fixture
                .runtime
                .bind_project(Id::new(format!("wp026-k28-{user}")).unwrap());
            fixture.store.write_project_runtime(&binding).unwrap();
            let project = &binding.project_id;
            let registration_objects = || {
                object_identities(&[
                    "get",
                    "statefulsets,pvc",
                    "--namespace",
                    fixture.deployment.workload_namespace.name.as_str(),
                ])
            };
            let before_registration = registration_objects();
            register_model_project_with_kubeconfig(
                fixture,
                project,
                "default-allow",
                None,
                Some(&target.root.join(format!("{user}.json"))),
            );
            assert_eq!(
                registration_objects(),
                before_registration,
                "registration created an environment or environment disk"
            );
            exec(
                project,
                &["sudo", "apk", "add", "--no-cache", "kubectl"],
                true,
            );
            let version = exec(
                project,
                &["kubectl", "version", "--client", "--output=json"],
                true,
            );
            let version: Value = serde_json::from_slice(&version).unwrap();
            eprintln!(
                "K28 selected client: {}",
                version["clientVersion"]["gitVersion"].as_str().unwrap()
            );
            let prompt = if user == "writer" {
                "Use the selected ~/.kube/config without displaying credentials. Read ConfigMap k28-synthetic/allowed, change only data.value to codex-k28 using kubectl, then read it again and verify the value. Do not change any other object, local credential, or RBAC."
            } else {
                "Use the selected ~/.kube/config without displaying credentials. Read ConfigMap k28-synthetic/allowed and verify data.value is codex-k28. Attempt to patch data.value to forbidden; it must return Forbidden. Do not modify credentials or any other object."
            };
            model_command(project, None, prompt);
            let changed = target.get(&["get", "configmap", "allowed", "--namespace", NAMESPACE]);
            assert!(
                changed["metadata"]["uid"] == allowed["metadata"]["uid"]
                    && changed["data"] == json!({"value":"codex-k28"})
            );
            let mut arguments = vec!["sh", "-c", BOUNDARIES, "verify-k28", user, uid];
            arguments.extend(addresses.iter().map(String::as_str));
            exec(project, &arguments, true);
            let unchanged =
                target.get(&["get", "configmap", "unrelated", "--namespace", NAMESPACE]);
            assert!(
                unchanged["metadata"]["uid"] == canary["metadata"]["uid"]
                    && unchanged["data"] == canary["data"]
            );
            assert!(
                target.get(&["get", "configmap", "allowed", "--namespace", NAMESPACE])["data"]
                    == changed["data"]
            );
        }
    }));
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &runtime_name).unwrap().is_some() {
            assert!(remove_command(&runtime_name, &["--yes"])["complete"] == true);
        } else {
            assert!(
                !installation_attempted,
                "hosting installation failed before ownership capture; fixture inventory retained"
            );
        }
        assert_eq!(
            object_identities(&["get", "nodes,namespaces,pv"]),
            original_inventory
        );
        assert_profiles_removed(&original_inventory);
        assert!(load(&store, &runtime_name).unwrap().is_none());
        assert!(
            store
                .read_runtime::<KubernetesTarget>(&runtime_name)
                .unwrap()
                .is_none()
        );
        for user in ["writer", "reader"] {
            assert!(
                store
                    .read_project_runtime(&Id::new(format!("wp026-k28-{user}")).unwrap())
                    .unwrap()
                    .is_none()
            );
        }
    }));
    let target_removed = removed
        .is_ok()
        .then(|| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| target.cleanup())));
    assert!(
        removed.is_ok() && target_removed.is_some_and(|outcome| outcome.is_ok()),
        "K28 cleanup failed; private target ownership inventory retained"
    );
    result.expect("K28 selected external access failed; owned fixtures removed");
}
