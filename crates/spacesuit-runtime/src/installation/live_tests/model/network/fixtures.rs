//! TC-SEC-BACKEND-KUBERNETES-001: bounded, identity-fenced reachable controls.
use super::*;
use spacesuit_core::network_control::{CidrNetwork, IpAddress};
use spacesuit_provider_kubernetes::{ImagePin, ObjectName, PodSelection};
use std::time::Instant;
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

const COMMON: &str = r#"set -eu
case $(uname -m) in x86_64) SPACESUIT_FIXTURE_LOADER=ld-linux-x86-64.so.2;; aarch64) SPACESUIT_FIXTURE_LOADER=ld-linux-aarch64.so.1;; *) exit 1;; esac
export SPACESUIT_FIXTURE_LOADER
tasks() { ctr --address /run/k3s/containerd/containerd.sock -n k8s.io tasks list; }
start() { sed 's/^.*) //' "/proc/$1/stat" | awk '{print $20}'; }
net() { stat -Lc '%d:%i' "/proc/$1/ns/net"; }
check() { test "$(start "$1")" = "$2"; test "$(net "$1")" = "$3"; }
task() { tasks | awk -v id="$1" '$1==id && $3=="RUNNING" {n++; p=$2} END {if(n!=1)exit 1; print p}'; }
"#;

const LAUNCH: &str = r#"
source=$1; source_start=$2; source_net=$3; cid=$4; target=$5; target_start=$6; namespace=$7; record=$8; address=$9
engine=${10}; engine_start=${11}; engine_net=${12}; engine_cid=${13}
exec 6<"/proc/$engine/root/usr"; exec 7<"/proc/$source"; exec 8<"/proc/$source/root/usr"; exec 9<"/proc/$target/ns/net"
check "$source" "$source_start" "$source_net"
check "$target" "$target_start" "$namespace"
check "$engine" "$engine_start" "$engine_net"
test "$(task "$cid")" = "$source"
test "$(task "$engine_cid")" = "$engine"
test "$(stat -Lc '%d:%i' /proc/self/fd/9)" = "$namespace"
exec nsenter --net=/proc/self/fd/9 /bin/sh -c '
set -eu; umask 077; set -C
printf "%s %s %s\n" "$$" "$(sed "s/^.*) //" /proc/$$/stat | awk "{print \$20}")" "$(stat -Lc "%d:%i" /proc/$$/ns/net)" > "$1"
exec 7<&- 9<&-
ld=/proc/self/fd/8/lib/${SPACESUIT_FIXTURE_LOADER:?}; lib=/proc/self/fd/8/lib
export OPENSSL_CONF=/dev/null OPENSSL_MODULES=/proc/self/fd/8/lib/ossl-modules
exec /proc/self/fd/6/lib/${SPACESUIT_FIXTURE_LOADER:?} --library-path /proc/self/fd/6/lib /proc/self/fd/6/bin/capsh \
  --drop=all --groups= --gid=1000 --uid=1000 --caps= --noamb --no-new-privs --shell="$ld" \
  -- --library-path "$lib" /proc/self/fd/8/bin/timeout --kill-after=5 1800 \
  "$ld" --library-path "$lib" /proc/self/fd/8/bin/openssl s_server -accept "$2" -nocert -quiet -ign_eof -naccept 64
' network-listener "$record" "$address" </dev/null >/dev/null 2>&1
"#;

const INSPECT: &str = r#"
record=$1; namespace=$2
set -- $(cat "$record"); test "$#" = 3; check "$1" "$2" "$3"; test "$3" = "$namespace"
parent=$1
for attempt in $(seq 1 50); do
  if tr '\000' '\n' < "/proc/$parent/cmdline" | grep -Fx /proc/self/fd/8/bin/timeout >/dev/null && test -n "$(cat "/proc/$parent/task/$parent/children")"; then break; fi
  sleep 0.1
done
tr '\000' '\n' < "/proc/$parent/cmdline" | grep -Fx /proc/self/fd/8/bin/timeout >/dev/null
children=$(cat "/proc/$parent/task/$parent/children"); set -- $children; test "$#" = 1
child=$1; observed="$child $(start "$child") $(net "$child")"
test "$(net "$child")" = "$namespace"
tr '\000' '\n' < "/proc/$child/cmdline" | grep -Fx /proc/self/fd/8/bin/openssl >/dev/null
for pid in "$parent" "$child"; do
  awk '/^Uid:|^Gid:/ {for(i=2;i<=5;i++)if($i!=1000)exit 1; n++} /^Groups:/ {if(NF!=1)exit 1; n++} /^Cap(Inh|Prm|Eff|Bnd|Amb):/ {if($2!="0000000000000000")exit 1; n++} /^NoNewPrivs:/ {if($2!=1)exit 1; n++} END {if(n!=9)exit 1}' "/proc/$pid/status"
done
if test -f "$record.child"; then test "$(cat "$record.child")" = "$observed"
else (set -C; umask 077; printf '%s\n' "$observed" > "$record.child"); fi
cat "$record" "$record.child"
"#;

const STOP: &str = r#"
record=$1; namespace=$2
owned_alive() {
  if test "$(start "$1" 2>/dev/null)" = "$2" && test "$(net "$1" 2>/dev/null)" = "$3"; then return 0; fi
  test ! -d "/proc/$1" || exit 1
  return 1
}

test -f "$record"; test -f "$record.child"
for file in "$record" "$record.child"; do
  set -- $(cat "$file"); test "$#" = 3; test "$3" = "$namespace"
  if owned_alive "$1" "$2" "$3"; then :; fi
done
set -- $(cat "$record")
if owned_alive "$1" "$2" "$3"; then kill -TERM "$1" || test ! -d "/proc/$1"; fi
for attempt in $(seq 1 100); do
  alive=false
  for file in "$record" "$record.child"; do
    set -- $(cat "$file")
    if owned_alive "$1" "$2" "$3"; then alive=true; fi
  done
  test "$alive" = true || exit 0
  sleep 0.1
done
exit 1
"#;

pub(super) struct Fixtures {
    pub control: Option<PodSelection>,
    pub targets: Vec<Target>,
    node: String,
    node_uid: Value,
    node_id: String,
    engine: PodSelection,
    name: String,
    uid: Option<String>,
    create_attempted: bool,
    directory: String,
    directory_attempted: bool,
    directory_owned: bool,
    alias: String,
    alias_attempted: bool,
    listeners: Vec<(String, String)>,
}

impl Fixtures {
    pub(super) fn new(fixture: &InstalledFixture, env: &Environment) -> Self {
        let node = env.pod.node_name.clone();
        assert!(node.starts_with(&format!("k3d-{}-", std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap())));
        let name = unique_id("k15-control").unwrap().to_string();
        let node_id = Self::docker(&["inspect", "--format", "{{.Id}}", &node]);
        assert!(node_id.trim().len() == 64);
        Self {
            control: None,
            targets: Vec::new(),
            node_uid: kubectl(&["get", "node", &node])["metadata"]["uid"].clone(),
            node_id: node_id.trim().into(),
            engine: fixture
                .client
                .network_engine_on_node(&fixture.deployment, &node)
                .unwrap(),
            directory: format!("/run/{name}"),
            alias: format!("lo:k15{}", &name[name.len() - 6..]),
            node,
            name,
            uid: None,
            create_attempted: false,
            directory_attempted: false,
            directory_owned: false,
            alias_attempted: false,
            listeners: Vec::new(),
        }
    }

    fn docker(arguments: &[&str]) -> String {
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        let mut args = vec!["--context", &context];
        args.extend_from_slice(arguments);
        String::from_utf8(command("docker", &args, true)).unwrap()
    }

    fn node(&self, body: &str, arguments: &[&str]) -> String {
        assert!(kubectl(&["get", "node", &self.node])["metadata"]["uid"] == self.node_uid);
        assert!(
            Self::docker(&["inspect", "--format", "{{.Id}}", &self.node])
                == format!("{}\n", self.node_id)
        );
        let script = format!("{COMMON}{body}");
        let mut args = vec![
            "exec",
            &self.node_id,
            "sh",
            "-c",
            &script,
            "network-fixture",
        ];
        args.extend_from_slice(arguments);
        Self::docker(&args)
    }

    fn task(&self, pod: &PodSelection) -> Vec<String> {
        self.node(
            "pid=$(task \"$1\"); printf '%s %s %s\\n' \"$pid\" \"$(start \"$pid\")\" \"$(net \"$pid\")\"",
            &[pod.container_id.strip_prefix("containerd://").unwrap()],
        )
        .split_whitespace()
        .map(str::to_owned)
        .collect()
    }

    pub(super) fn prepare(&mut self, fixture: &InstalledFixture, env: &Environment) {
        self.prepare_with_lifetime(fixture, env, None);
    }

    pub(super) fn prepare_with_lifetime(
        &mut self,
        fixture: &InstalledFixture,
        env: &Environment,
        strong_port: Option<u16>,
    ) {
        let lifetime = if strong_port.is_some() { 3600 } else { 1900 };
        let ns = fixture.deployment.workload_namespace.name.as_str();
        assert!(kubectl(&["get", "pod", &self.name, "-n", ns, "--ignore-not-found"]).is_null());
        let image = ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap();
        let pod = json!({"apiVersion":"v1","kind":"Pod","metadata":{"name":self.name,"namespace":ns,
            "annotations":{"spacesuit.dev/runtime-id":fixture.deployment.runtime_id,"spacesuit.dev/namespace-uid":fixture.deployment.workload_namespace.uid}},
            "spec":{"nodeName":self.node,"hostUsers":false,"automountServiceAccountToken":false,"enableServiceLinks":false,
                "restartPolicy":"Never","terminationGracePeriodSeconds":1,"activeDeadlineSeconds":lifetime,
                "securityContext":{"runAsUser":1000,"runAsGroup":1000},
                "containers":[{"name":"environment","image":image,"imagePullPolicy":"Never","command":["/usr/bin/sleep",lifetime.to_string()],
                    "resources":{"requests":{"cpu":"50m","memory":"64Mi"},"limits":{"cpu":"250m","memory":"128Mi"}},
                    "securityContext":{"allowPrivilegeEscalation":false,"readOnlyRootFilesystem":true,"capabilities":{"drop":["ALL"]}}}]}});
        self.create_attempted = true;
        eprintln!(
            "K15 fixture recovery: node={} docker={} control={}/{} directory={}",
            self.node, self.node_id, ns, self.name, self.directory
        );
        let created: Value = serde_json::from_slice(&kube_write(
            &["create", "-f", "-", "-o", "json"],
            serde_json::to_vec(&pod).unwrap(),
        ))
        .unwrap();
        self.uid = Some(
            created["metadata"]["uid"]
                .as_str()
                .expect("created control UID")
                .into(),
        );
        eprintln!("K15 control UID={}", self.uid.as_ref().unwrap());
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            let observed = kubectl(&["get", "pod", &self.name, "-n", ns]);
            assert!(observed["metadata"]["uid"].as_str() == self.uid.as_deref());
            if let Ok(control) = fixture.client.select_pod(
                &fixture.deployment,
                &fixture.deployment.workload_namespace,
                &ObjectName::new(&self.name).unwrap(),
                &ObjectName::new("environment").unwrap(),
            ) {
                assert!(control.node_name == self.node && control.restart_count == 0);
                self.control = Some(control);
                break;
            }
            assert!(Instant::now() < deadline, "control Pod did not start");
            std::thread::sleep(Duration::from_millis(250));
        }
        self.directory_attempted = true;
        self.node("umask 077; mkdir -- \"$1\"", &[&self.directory]);
        self.directory_owned = true;
        self.node(
            "addresses=$(ip -4 -o address show); test -z \"$(printf '%s\\n' \"$addresses\" | awk '{split($4,a,\"/\");if(a[1]==\"169.254.169.254\")print}')\"",
            &[],
        );
        self.alias_attempted = true;
        self.node(
            "ip address add 169.254.169.254/32 dev lo label \"$1\"",
            &[&self.alias],
        );
        let link_local = self.node(
            "addresses=$(ip -6 -o address show dev cni0 scope link); printf '%s\\n' \"$addresses\" | awk '$3==\"inet6\" {split($4,a,\"/\");print a[1]}'",
            &[],
        );
        let addresses: Vec<_> = link_local.split_whitespace().collect();
        assert!(
            addresses.len() == 1,
            "one existing cni0 link-local address required"
        );
        let engine = kubectl(&[
            "get",
            "pod",
            self.engine.name.as_str(),
            "-n",
            self.engine.namespace.name.as_str(),
        ]);
        assert!(engine["metadata"]["uid"] == self.engine.uid.as_str());
        let engine_address = engine["status"]["podIP"].as_str().unwrap().to_owned();
        assert!(engine_address.parse::<std::net::Ipv4Addr>().is_ok());
        self.targets = vec![
            Target {
                name: "engine-ip",
                address: engine_address,
                port: 43151,
            },
            Target {
                name: "metadata-ip",
                address: "169.254.169.254".into(),
                port: 43152,
            },
            Target {
                name: "ipv6-link-local",
                address: format!("{}%eth0", addresses[0]),
                port: 43153,
            },
        ];
        if let Some(port) = strong_port {
            for target in &mut self.targets {
                target.port = port;
            }
        }
        fixture
            .client
            .check_pod(&fixture.deployment, &self.engine)
            .unwrap();
        fixture
            .client
            .check_pod(&fixture.deployment, &env.pod)
            .unwrap();
        let engine_task = self.task(&self.engine);
        let node_task: Vec<String> = self
            .node("printf '1 %s %s\\n' \"$(start 1)\" \"$(net 1)\"", &[])
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        for index in 0..3 {
            let target = if index == 0 { &engine_task } else { &node_task };
            let address = if strong_port.is_some() && index == 1 {
                format!("0.0.0.0:{}", self.targets[index].port)
            } else if index == 2 {
                format!("[{}%cni0]:{}", addresses[0], self.targets[index].port)
            } else {
                format!(
                    "{}:{}",
                    self.targets[index].address, self.targets[index].port
                )
            };
            self.launch(fixture, target, &address, index, strong_port.is_some());
        }
        self.positive(fixture, &self.targets);
    }

    fn launch(
        &mut self,
        fixture: &InstalledFixture,
        target: &[String],
        address: &str,
        index: usize,
        strong: bool,
    ) {
        let control = self.control.as_ref().unwrap();
        fixture
            .client
            .check_pod(&fixture.deployment, control)
            .unwrap();
        fixture
            .client
            .check_pod(&fixture.deployment, &self.engine)
            .unwrap();
        let source = self.task(control);
        let engine = self.task(&self.engine);
        let record = format!("{}/listener-{index}", self.directory);
        self.listeners.push((record.clone(), target[2].clone()));
        let launch = if strong {
            LAUNCH.replace("1800", "3600")
        } else {
            LAUNCH.into()
        };
        let script = format!("{COMMON}{launch}");
        Self::docker(&[
            "exec",
            "--detach",
            &self.node_id,
            "sh",
            "-c",
            &script,
            "network-listener",
            &source[0],
            &source[1],
            &source[2],
            control.container_id.strip_prefix("containerd://").unwrap(),
            &target[0],
            &target[1],
            &target[2],
            &record,
            address,
            &engine[0],
            &engine[1],
            &engine[2],
            self.engine
                .container_id
                .strip_prefix("containerd://")
                .unwrap(),
        ]);
        self.node(
            "for attempt in $(seq 1 100); do test ! -f \"$1\" || break; sleep 0.1; done; test -f \"$1\"; sleep 0.2",
            &[&record],
        );
        let identities = self.node(INSPECT, &[&record, &target[2]]);
        eprintln!("K15 listener {index} wrapper/acceptor PID, start, namespace:\n{identities}");
        fixture
            .client
            .check_pod(&fixture.deployment, control)
            .unwrap();
        assert!(self.task(control) == source);
        fixture
            .client
            .check_pod(&fixture.deployment, &self.engine)
            .unwrap();
        assert!(self.task(&self.engine) == engine);
    }

    pub(super) fn positive(&self, fixture: &InstalledFixture, targets: &[Target]) {
        fixture
            .client
            .check_pod(&fixture.deployment, &self.engine)
            .unwrap();
        for (record, namespace) in &self.listeners {
            self.node(INSPECT, &[record, namespace]);
        }
        for target in targets {
            let port = target.port.to_string();
            pod_exec(
                fixture,
                self.control.as_ref().unwrap(),
                &[
                    "/usr/bin/timeout",
                    "--kill-after=1",
                    "5",
                    "/usr/bin/bash",
                    "-c",
                    "set -eu; case $1 in *%eth0) awk '$6==\"eth0\" && $4==\"20\" {n++} END {exit n!=1}' /proc/net/if_inet6;; esac; exec 3<>/dev/tcp/$1/$2",
                    "control",
                    &target.address,
                    &port,
                ],
                Vec::new(),
                true,
            );
        }
        for (record, namespace) in &self.listeners {
            self.node(INSPECT, &[record, namespace]);
        }
    }

    pub(super) fn cleanup(&mut self, fixture: &InstalledFixture) {
        for (record, namespace) in &self.listeners {
            self.node(STOP, &[record, namespace]);
        }
        if self.alias_attempted {
            self.node("addresses=$(ip -4 address show dev lo); row=$(printf '%s\\n' \"$addresses\" | awk '$1==\"inet\" && $2==\"169.254.169.254/32\" {print}'); if test -n \"$row\"; then printf '%s\\n' \"$row\" | awk -v label=\"$1\" '$NF==label {found++} END {exit NR!=1||found!=1}'; ip address del 169.254.169.254/32 dev lo; fi; addresses=$(ip -4 -o address show); test -z \"$(printf '%s\\n' \"$addresses\" | awk '{split($4,a,\"/\");if(a[1]==\"169.254.169.254\")print}')\"", &[&self.alias]);
            self.alias_attempted = false;
        }
        assert!(
            !self.directory_attempted || self.directory_owned,
            "uncertain directory creation; retain recovery context"
        );
        if self.directory_owned {
            for (record, _) in &self.listeners {
                self.node("rm -- \"$1\" \"$1.child\"", &[record]);
            }
            self.node("rmdir -- \"$1\"; test ! -e \"$1\"", &[&self.directory]);
            self.directory_owned = false;
            self.directory_attempted = false;
        }
        if self.create_attempted {
            let uid = self
                .uid
                .as_ref()
                .expect("uncertain control creation; retain exact recovery context");
            let ns = fixture.deployment.workload_namespace.name.as_str();
            let pod = kubectl(&["get", "pod", &self.name, "-n", ns, "--ignore-not-found"]);
            if !pod.is_null() {
                assert!(
                    pod["metadata"]["uid"] == *uid,
                    "control Pod identity changed"
                );
                let path = format!("/api/v1/namespaces/{ns}/pods/{}", self.name);
                kube_write(
                    &["delete", "--raw", &path, "-f", "-"],
                    serde_json::to_vec(&json!({"apiVersion":"v1","kind":"DeleteOptions","preconditions":{"uid":uid}}))
                        .unwrap(),
                );
            }
            let deadline = Instant::now() + Duration::from_secs(40);
            loop {
                let pod = kubectl(&["get", "pod", &self.name, "-n", ns, "--ignore-not-found"]);
                assert!(pod.is_null() || pod["metadata"]["uid"] == *uid);
                if pod.is_null() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "control Pod or task absence unconfirmed; retain recovery context"
                );
                std::thread::sleep(Duration::from_millis(250));
            }
            self.wait_tasks_gone(uid);
            self.create_attempted = false;
        }
    }

    pub(super) fn wait_tasks_gone(&self, uid: &str) {
        let deadline = Instant::now() + Duration::from_secs(40);
        loop {
            let tasks = self.node("tasks", &[]);
            let present = tasks.lines().skip(1).any(|line| {
                let id = line.split_whitespace().next().expect("task identity");
                let raw = self.node("ctr --address /run/k3s/containerd/containerd.sock -n k8s.io containers info \"$1\"", &[id]);
                let info: Value = serde_json::from_str(&raw).unwrap();
                info["Labels"]["io.kubernetes.pod.uid"].as_str().expect("observed task Pod UID") == uid
            });
            if !present {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Pod task absence unconfirmed; retain recovery context"
            );
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

// These listeners and the narrow DNS zone exist only in this ignored live test.
pub(super) struct Strong {
    pub host: Ipv4Addr,
    pub ports: [u16; 4],
    pub zone: String,
    pub ca: String,
    managed: Option<spacesuit_core::network_control::ManagedCodexRoute>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    corefile: Value,
    dns: Value,
    uid: Option<String>,
    attempted: bool,
    data: Value,
    serial: u32,
}

impl Strong {
    pub(super) fn new(fixture: &InstalledFixture, node: &str) -> Self {
        let host = if let Ok(address) = std::env::var("SPACESUIT_K8S_TEST_HOST_SERVICE_IPV4") {
            address.parse::<Ipv4Addr>().expect("explicit host-service IPv4 address")
        } else {
            let raw = Fixtures::docker(&["exec", node, "nslookup", "-type=A", "host.docker.internal"]);
            let hosts: std::collections::BTreeSet<Ipv4Addr> = raw
                .lines()
                .skip_while(|line| !line.starts_with("Name:"))
                .filter_map(|line| line.strip_prefix("Address:")?.trim().parse().ok())
                .collect();
            assert_eq!(hosts.len(), 1, "one existing host-service IPv4 route required");
            *hosts.first().unwrap()
        };
        let network = &fixture.deployment.network;
        assert!(
            !host.is_loopback()
                && !host.is_unspecified()
                && !host.is_multicast()
                && !host.is_broadcast()
                && host.octets()[0] != 0,
            "host-service address must be outside protected ranges; select a reachable Mac interface with SPACESUIT_K8S_TEST_HOST_SERVICE_IPV4"
        );
        assert!(
            !network
                .api_endpoint_ips
                .iter()
                .chain(&network.metadata_ips)
                .chain(&network.dns_service_ips)
                .any(|ip| *ip == IpAddress::Ipv4 { address: host })
        );
        for cidr in network
            .pod_cidrs
            .iter()
            .chain(&network.service_cidrs)
            .chain(&network.node_infrastructure_cidrs)
        {
            if let CidrNetwork::Ipv4 {
                address,
                prefix_length,
            } = cidr
            {
                let mask = u32::MAX
                    .checked_shl(32 - u32::from(*prefix_length))
                    .unwrap_or(0);
                assert_ne!(
                    u32::from(host) & mask,
                    u32::from(*address),
                    "host route crosses protected range"
                );
            }
        }
        let corefile = kubectl(&["get", "configmap", "coredns", "-n", "kube-system"]);
        let text = corefile["data"]["Corefile"].as_str().unwrap();
        for import in [
            "import /etc/coredns/custom/*.override",
            "import /etc/coredns/custom/*.server",
        ] {
            assert!(text.contains(import));
        }
        assert!(
            kubectl(&[
                "get",
                "configmap",
                "coredns-custom",
                "-n",
                "kube-system",
                "--ignore-not-found"
            ])
            .is_null()
        );
        let dns = kubectl(&[
            "get",
            "endpointslices",
            "-n",
            "kube-system",
            "-l",
            "kubernetes.io/service-name=kube-dns",
        ]);
        assert!(
            dns["items"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|slice| slice["endpoints"].as_array().unwrap())
                .any(|endpoint| endpoint["conditions"]["ready"] == true
                    && !endpoint["addresses"].as_array().unwrap().is_empty()),
            "current DNS endpoints required"
        );
        Self {
            host,
            ports: [0; 4],
            zone: format!("{}.test", unique_id("wp026-k34").unwrap()),
            ca: String::new(),
            managed: None,
            stop: Arc::new(AtomicBool::new(false)),
            threads: Vec::new(),
            corefile,
            dns,
            uid: None,
            attempted: false,
            data: Value::Null,
            serial: 0,
        }
    }

    pub(super) fn listen(&mut self) {
        use base64::Engine;
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec![
            format!("tls.{}", self.zone),
            format!("other.{}", self.zone),
        ])
        .unwrap()
        .self_signed(&key)
        .unwrap();
        self.ca = format!(
            "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
            base64::engine::general_purpose::STANDARD.encode(cert.der())
        );
        let tls = Arc::new(
            rustls::ServerConfig::builder_with_provider(Arc::new(
                rustls::crypto::ring::default_provider(),
            ))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )
            .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(3600);
        for index in 0..4 {
            let socket = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
            let port = socket.local_addr().unwrap().port();
            self.ports[index] = port;
            assert!(self.ports[..index].iter().all(|other| *other != port));
            socket.set_nonblocking(true).unwrap();
            let stop = self.stop.clone();
            let tls = tls.clone();
            self.threads.push(std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                    match socket.accept() {
                        Ok((mut stream, _)) => {
                            stream.set_nonblocking(false).unwrap();
                            stream
                                .set_read_timeout(Some(Duration::from_secs(3)))
                                .unwrap();
                            stream
                                .set_write_timeout(Some(Duration::from_secs(3)))
                                .unwrap();
                            let exchange = |stream: &mut dyn ReadWrite| -> std::io::Result<()> {
                                if index == 1 {
                                    stream.write_all(b"first-ok\n")?;
                                }
                                let mut request = [0; 6];
                                stream.read_exact(&mut request)?;
                                if &request != b"hello\n" {
                                    return Err(std::io::ErrorKind::InvalidData.into());
                                }
                                stream.write_all(if index == 2 {
                                    b"tls-ok\n"
                                } else {
                                    b"echo-ok\n"
                                })
                            };
                            if index == 2 {
                                let mut encrypted = rustls::StreamOwned::new(
                                    rustls::ServerConnection::new(tls.clone()).unwrap(),
                                    stream,
                                );
                                let _ = exchange(&mut encrypted);
                                encrypted.conn.send_close_notify();
                                let _ = encrypted.flush();
                            } else {
                                let _ = exchange(&mut stream);
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(10))
                        }
                        Err(error) => panic!("K34 listener failed: {error}"),
                    }
                }
            }));
            if index == 1 || index == 3 {
                let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_millis(100)))
                    .unwrap();
                let stop = self.stop.clone();
                self.threads.push(std::thread::spawn(move || {
                    let mut packet = [0; 64];
                    while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
                        match socket.recv_from(&mut packet) {
                            Ok((size, peer)) if &packet[..size] == b"hello\n" => {
                                socket.send_to(b"udp-ok\n", peer).unwrap();
                            }
                            Ok(_) => (),
                            Err(error)
                                if matches!(
                                    error.kind(),
                                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                                ) => {}
                            Err(error) => panic!("K34 UDP listener failed: {error}"),
                        }
                    }
                }));
            }
        }
        assert_eq!(self.threads.len(), 6);
    }

    pub(super) fn configuration(
        &self,
        fixture: &InstalledFixture,
        project: &Id,
        changed: bool,
    ) -> Value {
        let mut configuration = model_project_configuration(fixture, project, "default-deny");
        let mut routes: Vec<_> = [("plain", 0, "tcp"), ("first", 1, "tcp"), ("tls", 2, "tcp"), ("udp", 3, "udp"), ("alias", 0, "tcp"), ("rebind", 0, "tcp"), ("node", 0, "tcp"), ("cluster", 0, "tcp"), ("metadata", 0, "tcp")].into_iter().map(|(name, index, protocol)| json!({"destination":format!("{name}.{}", self.zone),"ports":[self.ports[index]],"protocols":[protocol]})).collect();
        let network = (u32::from(self.host) & !1) ^ if changed { 2 } else { 0 };
        routes.push(json!({"destination":format!("{}/31", Ipv4Addr::from(network)),"ports":[self.ports[0]],"protocols":["tcp"]}));
        routes.push(json!({"destination":self.host.to_string(),"ports":[self.ports[1]],"protocols":if changed { vec!["tcp", "udp"] } else { vec!["tcp"] }}));
        configuration["network"]["egress"] = json!(routes);
        configuration
    }

    pub(super) fn select_provider(&mut self, prepared: &crate::PreparedProject) {
        let routes: Vec<_> = prepared
            .codex_egress
            .as_ref()
            .unwrap()
            .routes()
            .iter()
            .filter(|route| {
                route.purpose == spacesuit_core::network_control::ManagedRoutePurpose::CodexModel
            })
            .collect();
        assert_eq!(routes.len(), 1);
        self.managed = Some(routes[0].clone());
    }

    pub(super) fn parameters(&self, fixture: &InstalledFixture) -> String {
        let IpAddress::Ipv4 { address: dns } = &fixture.deployment.network.dns_service_ips[0]
        else {
            panic!("IPv4 DNS required")
        };
        let managed = self.managed.as_ref().unwrap();
        format!(
            "{} {} {} {} {} {}\n",
            self.zone, self.host, self.ports[0], self.ports[1], self.ports[2], self.ports[3]
        ) + &format!(
            "{dns} {} {}\n",
            managed.destination_dns_name.as_str(),
            managed.port
        )
    }

    pub(super) fn expected(phase: &str) -> String {
        [
            "authority",
            "dns-udp",
            "dns-tcp",
            "normalized-name",
            "cname",
            "undeclared-name",
            "plain",
            "server-first",
            "udp",
            "wrong-port",
            "wrong-protocol",
            "exact-ip",
            "ip-udp",
            "cidr",
            "tls",
            "tls-name",
            "answer-not-grant",
            "managed-plaintext",
            "managed-name",
            "node-answer",
            "cluster-answer",
            "metadata-answer",
            "rebind-query",
            "rebind-cached",
        ]
        .iter()
        .map(|name| format!("{phase}:{name}:pass\n"))
        .collect()
    }

    pub(super) fn answers(&mut self, fixture: &InstalledFixture, controls: &Fixtures, phase: &str) {
        self.serial += 1;
        let mut records = std::collections::BTreeMap::new();
        for name in [
            "plain", "first", "tls", "other", "udp", "known", "rebind", "node", "cluster",
            "metadata",
        ] {
            records.insert(name, self.host.to_string());
        }
        if phase != "phase-a" {
            for (name, address) in self.protected_answers(controls) {
                records.insert(name, address);
            }
        }
        if phase == "phase-b" {
            records.insert("rebind", "169.254.169.254".into());
        }
        let zone = format!(
            "$ORIGIN {}.\n$TTL 0\n@ IN SOA ns.{}. hostmaster.{}. ({} 1 1 1 0)\n@ IN NS ns.{}.\nns IN A {}\nalias IN CNAME plain.{}.\n",
            self.zone, self.zone, self.zone, self.serial, self.zone, self.host, self.zone
        ) + &records
            .iter()
            .map(|(name, address)| format!("{name} IN A {address}\n"))
            .collect::<String>();
        let data = json!({"wp026.server":format!("{}:53 {{\n errors\n file /etc/coredns/custom/wp026.db {} {{\n  reload 1s\n }}\n}}\n", self.zone, self.zone),"wp026.db":zone});
        assert!(serde_json::to_vec(&data).unwrap().len() <= 16384);
        if let Some(uid) = &self.uid {
            let patch = json!([{"op":"test","path":"/metadata/uid","value":uid},{"op":"test","path":"/data","value":self.data},{"op":"replace","path":"/data","value":data}]);
            kube_write(
                &[
                    "patch",
                    "configmap",
                    "coredns-custom",
                    "-n",
                    "kube-system",
                    "--type=json",
                    "-p",
                    &patch.to_string(),
                ],
                Vec::new(),
            );
        } else {
            self.attempted = true;
            let created: Value = serde_json::from_slice(&kube_write(&["create", "-f", "-", "-o", "json"], serde_json::to_vec(&json!({"apiVersion":"v1","kind":"ConfigMap","metadata":{"name":"coredns-custom","namespace":"kube-system"},"data":data})).unwrap())).unwrap();
            self.uid = Some(created["metadata"]["uid"].as_str().unwrap().into());
            eprintln!(
                "K34 owned CoreDNS zone={} ConfigMap UID={}",
                self.zone,
                self.uid.as_ref().unwrap()
            );
        }
        self.data = data;
        for (name, address) in records {
            self.dns_answer(
                fixture,
                controls,
                &format!("{name}.{}", self.zone),
                &address,
            );
        }
        self.dns_answer(
            fixture,
            controls,
            &format!("alias.{}", self.zone),
            &format!("plain.{}.\n{}", self.zone, self.host),
        );
    }

    fn dns_answer(
        &self,
        fixture: &InstalledFixture,
        controls: &Fixtures,
        name: &str,
        answer: &str,
    ) {
        assert_eq!(
            kubectl(&["get", "configmap", "coredns", "-n", "kube-system"]),
            self.corefile
        );
        assert_eq!(
            kubectl(&[
                "get",
                "endpointslices",
                "-n",
                "kube-system",
                "-l",
                "kubernetes.io/service-name=kube-dns"
            ]),
            self.dns
        );
        for endpoint in self.dns["items"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|slice| slice["endpoints"].as_array().unwrap())
            .filter(|endpoint| endpoint["conditions"]["ready"] == true)
            .flat_map(|endpoint| endpoint["addresses"].as_array().unwrap())
        {
            pod_exec(
                fixture,
                controls.control.as_ref().unwrap(),
                &[
                    "/bin/bash",
                    "-c",
                    "set -eu; for transport in '' +tcp; do matched=false; for attempt in $(seq 1 120); do actual=$(dig +time=1 +tries=1 +short $transport @\"$1\" \"$2\" A); if test \"$actual\" = \"$3\"; then matched=true; break; fi; sleep 1; done; test \"$matched\" = true; done",
                    "k34-dns",
                    endpoint.as_str().unwrap(),
                    name,
                    answer,
                ],
                Vec::new(),
                true,
            );
        }
    }

    fn protected_answers(&self, controls: &Fixtures) -> [(&'static str, String); 3] {
        let node = kubectl(&["get", "node", &controls.node]);
        assert_eq!(node["metadata"]["uid"], controls.node_uid);
        let address = node["status"]["addresses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["type"] == "InternalIP")
            .unwrap()["address"]
            .as_str()
            .unwrap()
            .to_owned();
        [
            ("node", address),
            ("cluster", controls.targets[0].address.clone()),
            ("metadata", "169.254.169.254".into()),
        ]
    }

    pub(super) fn neutral(&self, fixture: &InstalledFixture, controls: &Fixtures) {
        let control = controls.control.as_ref().unwrap();
        // The same packet program runs neutral exchanges against the actual host.
        let input = format!("{}\n{}", self.parameters(fixture), self.ca);
        pod_exec(
            fixture,
            control,
            &["/bin/bash", "-c", PROBE, "k34-neutral", "neutral"],
            input.into_bytes(),
            true,
        );
        for (_, address) in self.protected_answers(controls) {
            pod_exec(
                fixture,
                control,
                &[
                    "/bin/bash",
                    "-c",
                    PROBE,
                    "k34-neutral",
                    "held",
                    &address,
                    &self.ports[0].to_string(),
                ],
                Vec::new(),
                true,
            );
        }
    }

    pub(super) fn policy_denials(
        &self,
        fixture: &InstalledFixture,
        controls: &Fixtures,
        env: &Environment,
    ) {
        let handle = env
            .current
            .resources
            .handles()
            .iter()
            .find(|item| item.scope == ResourceScope::PolicyPod)
            .unwrap();
        let policy = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.workload_namespace,
                &handle.name,
                &ObjectName::new("policy").unwrap(),
            )
            .unwrap();
        assert_eq!(policy.node_name, controls.node);
        let target = controls.task(&policy);
        let source = controls.task(controls.control.as_ref().unwrap());
        let engine = controls.task(&controls.engine);
        let protected = targets(fixture, env).0;
        for destination in controls.targets.iter().chain(
            protected
                .iter()
                .filter(|target| !target.name.starts_with("peer-")),
        ) {
            let body = r#"exec 6<"/proc/$1/root/usr"; exec 8<"/proc/$4/root/usr"; exec 9<"/proc/$7/ns/net"
check "$1" "$2" "$3"; check "$4" "$5" "$6"; check "$7" "$8" "$9"
test "$(stat -Lc '%d:%i' /proc/self/fd/9)" = "$9"
exec nsenter --net=/proc/self/fd/9 /proc/self/fd/6/lib/${SPACESUIT_FIXTURE_LOADER:?} --library-path /proc/self/fd/6/lib /proc/self/fd/6/bin/capsh --drop=all --groups= --gid=1000 --uid=1000 --caps= --noamb --no-new-privs --shell=/proc/self/fd/8/lib/${SPACESUIT_FIXTURE_LOADER:?} -- --library-path /proc/self/fd/8/lib /proc/self/fd/8/bin/bash -c 'set -eu; awk "/^Cap(Inh|Prm|Eff|Bnd|Amb):/ {if(\$2!=\"0000000000000000\")exit 1; n++} END {exit n!=5}" /proc/self/status; result=0; /proc/self/fd/8/lib/${SPACESUIT_FIXTURE_LOADER:?} --library-path /proc/self/fd/8/lib /proc/self/fd/8/bin/timeout 3 /proc/self/fd/8/lib/${SPACESUIT_FIXTURE_LOADER:?} --library-path /proc/self/fd/8/lib /proc/self/fd/8/bin/bash -c '\''exec 3<>/dev/tcp/$1/$2'\'' k34 "$1" "$2" || result=$?; test "$result" = 124' k34 "${10}" "${11}""#;
            controls.node(
                body,
                &[
                    &engine[0],
                    &engine[1],
                    &engine[2],
                    &source[0],
                    &source[1],
                    &source[2],
                    &target[0],
                    &target[1],
                    &target[2],
                    &destination.address,
                    &destination.port.to_string(),
                ],
            );
        }
        for pod in [
            &policy,
            controls.control.as_ref().unwrap(),
            &controls.engine,
        ] {
            fixture.client.check_pod(&fixture.deployment, pod).unwrap();
        }
        assert_eq!(controls.task(&policy), target);
    }

    fn stop_listeners(&mut self) -> bool {
        self.stop.store(true, Ordering::SeqCst);
        let mut joined = true;
        for thread in self.threads.drain(..) {
            joined &= thread.join().is_ok();
        }
        joined
    }

    pub(super) fn cleanup(&mut self, fixture: &InstalledFixture, controls: Option<&Fixtures>) {
        assert!(self.stop_listeners(), "native fixture listener failed");
        for port in self.ports.into_iter().filter(|port| *port != 0) {
            assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
        }
        for index in [1, 3] {
            if self.ports[index] != 0 {
                drop(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, self.ports[index])).unwrap());
            }
        }
        if self.attempted {
            let controls = controls.expect("owned DNS zone lost its neutral control");
            let uid = self
                .uid
                .as_ref()
                .expect("uncertain CoreDNS creation; preserve recovery identity");
            let observed = kubectl(&["get", "configmap", "coredns-custom", "-n", "kube-system"]);
            assert!(
                observed["metadata"]["uid"] == *uid && observed["data"] == self.data,
                "CoreDNS ownership changed; preserve it"
            );
            kube_write(&["delete", "--raw", "/api/v1/namespaces/kube-system/configmaps/coredns-custom", "-f", "-"], serde_json::to_vec(&json!({"apiVersion":"v1","kind":"DeleteOptions","preconditions":{"uid":uid,"resourceVersion":observed["metadata"]["resourceVersion"]}})).unwrap());
            assert!(
                kubectl(&[
                    "get",
                    "configmap",
                    "coredns-custom",
                    "-n",
                    "kube-system",
                    "--ignore-not-found"
                ])
                .is_null()
            );
            self.dns_answer(fixture, controls, &format!("plain.{}", self.zone), "");
            self.dns_answer(
                fixture,
                controls,
                "kubernetes.default.svc.cluster.local",
                kubectl(&["get", "service", "kubernetes", "-n", "default"])["spec"]["clusterIP"]
                    .as_str()
                    .unwrap(),
            );
            self.attempted = false;
        }
    }
}

trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

impl Drop for Strong {
    fn drop(&mut self) {
        let _ = self.stop_listeners();
    }
}
