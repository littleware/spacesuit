//! K11/K20 capped filesystem; the original claim directory remains underneath.
use crate::installation::live_tests::{model::exec, *};
use serde_json::{Value, json};
use spacesuit_core::configuration::Digest;
use spacesuit_provider_kubernetes::{KubernetesResourceSet, ResourceKind, ResourceScope};
use std::{cell::Cell, collections::BTreeSet, time::Instant};

pub(super) struct CappedDisk {
    node: String,
    node_uid: Value,
    docker: String,
    mount_namespace: String,
    namespace: String,
    workload: String,
    workload_uid: Value,
    claim: String,
    claim_uid: Value,
    volume: String,
    volume_uid: Value,
    path: String,
    directory: String,
    filler: String,
    filler_id: Option<String>,
    directory_id: Option<String>,
    image_id: Option<String>,
    loop_device: Option<String>,
    device: String,
    mounted: Option<(String, String)>,
    original_id: String,
    tasks: BTreeSet<String>,
    uncertain: Cell<bool>,
}

impl CappedDisk {
    // Read-only construction: the caller retains this object before prepare().
    pub(super) fn discover(
        fixture: &InstalledFixture,
        connection: &crate::LaunchedEnvironment<KubernetesResourceSet>,
    ) -> Self {
        let owned = |kind, scope| {
            connection
                .resources
                .handles()
                .iter()
                .find(|h| h.kind == kind && h.scope == scope)
                .unwrap()
        };
        let claim = owned(
            ResourceKind::PersistentVolumeClaim,
            ResourceScope::Environment,
        );
        let workload = owned(ResourceKind::StatefulSet, ResourceScope::Compute);
        let primary = owned(ResourceKind::Pod, ResourceScope::Compute);
        let ns = fixture.deployment.workload_namespace.name.as_str();
        let pod = kubectl(&["get", "pod", primary.name.as_str(), "-n", ns]);
        assert_eq!(pod["metadata"]["uid"], primary.uid.as_str());
        let pvc = kubectl(&["get", "pvc", claim.name.as_str(), "-n", ns]);
        assert_eq!(pvc["metadata"]["uid"], claim.uid.as_str());
        let sts = kubectl(&["get", "statefulset", workload.name.as_str(), "-n", ns]);
        assert_eq!(sts["metadata"]["uid"], workload.uid.as_str());
        Self::selected(fixture, ns, &sts, &pvc, &pod)
    }

    pub(super) fn discover_system(fixture: &InstalledFixture, component: &str) -> Self {
        assert!(matches!(component, "controller" | "hub"));
        fixture
            .client
            .check_installation(&fixture.deployment)
            .unwrap();
        let namespace = &fixture.deployment.system_namespace;
        let ns = namespace.name.as_str();
        let sts = kubectl(&["get", "statefulset", component, "-n", ns]);
        let pvc = kubectl(&["get", "pvc", &format!("{component}-state"), "-n", ns]);
        for object in [&sts, &pvc] {
            assert_eq!(
                object["metadata"]["annotations"]["spacesuit.dev/runtime-id"],
                fixture.runtime.runtime_id.as_str()
            );
            assert_eq!(
                object["metadata"]["annotations"]["spacesuit.dev/namespace-uid"],
                namespace.uid.as_str()
            );
        }
        let pod = kubectl(&["get", "pod", &format!("{component}-0"), "-n", ns]);
        Self::selected(fixture, ns, &sts, &pvc, &pod)
    }

    fn selected(
        fixture: &InstalledFixture,
        ns: &str,
        sts: &Value,
        pvc: &Value,
        pod: &Value,
    ) -> Self {
        let workload = sts["metadata"]["name"].as_str().unwrap();
        let claim = pvc["metadata"]["name"].as_str().unwrap();
        assert_eq!(pod["metadata"]["name"], format!("{workload}-0"));
        assert!(
            pod["metadata"]["ownerReferences"]
                .as_array()
                .unwrap()
                .iter()
                .any(|owner| owner["uid"] == sts["metadata"]["uid"] && owner["controller"] == true)
        );
        assert!(
            pod["spec"]["volumes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|volume| volume["persistentVolumeClaim"]["claimName"] == claim)
        );
        let pv = kubectl(&["get", "pv", pvc["spec"]["volumeName"].as_str().unwrap()]);
        assert_eq!(pv["spec"]["claimRef"]["uid"], pvc["metadata"]["uid"]);
        assert_eq!(pv["spec"]["claimRef"]["name"], claim);
        assert_eq!(pv["spec"]["claimRef"]["namespace"], ns);
        let path = pv["spec"]["hostPath"]["path"].as_str().unwrap();
        assert!(path.starts_with(&format!(
            "/var/lib/spacesuit-shared/{}/",
            &Digest::of_text(fixture.runtime.runtime_id.as_str()).as_str()[7..39]
        )));
        assert!(!path.split('/').any(|p| matches!(p, "." | "..")));
        let node = pod["spec"]["nodeName"].as_str().unwrap();
        assert!(node.starts_with(&format!(
            "k3d-{}-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        let node_uid = node_observation(node)["metadata"]["uid"].clone();
        assert!(node_uid.as_str().is_some_and(|uid| !uid.is_empty()));
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        let details: Value = serde_json::from_slice(&command(
            "docker",
            &["--context", &context, "inspect", node],
            true,
        ))
        .unwrap();
        let details = &details[0];
        assert!(details["State"]["Running"] == true && details["HostConfig"]["Privileged"] == true);
        assert_eq!(details["Config"]["Hostname"], node);
        assert_eq!(
            details["Config"]["Labels"]["k3d.cluster"],
            setting("SPACESUIT_K8S_TEST_CLUSTER")
        );
        assert_eq!(
            details["Mounts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|m| m["Destination"] == "/var/lib/spacesuit-shared"
                    && m["Type"] == "volume"
                    && m["RW"] == true)
                .count(),
            1
        );
        let docker = details["Id"].as_str().unwrap().to_owned();
        let mount_namespace = String::from_utf8(command(
            "docker",
            &[
                "--context",
                &context,
                "exec",
                &docker,
                "readlink",
                "/proc/1/ns/mnt",
            ],
            true,
        ))
        .unwrap()
        .trim()
        .to_owned();
        Self {
            node: node.into(),
            node_uid,
            docker,
            mount_namespace,
            namespace: ns.into(),
            workload: workload.into(),
            workload_uid: sts["metadata"]["uid"].clone(),
            claim: claim.into(),
            claim_uid: pvc["metadata"]["uid"].clone(),
            volume: pv["metadata"]["name"].as_str().unwrap().into(),
            volume_uid: pv["metadata"]["uid"].clone(),
            path: path.into(),
            directory: format!(
                "/var/lib/spacesuit-shared/{}",
                unique_id("wp026-k11-cap").unwrap()
            ),
            filler: format!("{path}/.{}", unique_id("wp026-k11-fill").unwrap()),
            filler_id: None,
            directory_id: None,
            image_id: None,
            loop_device: None,
            device: String::new(),
            mounted: None,
            original_id: String::new(),
            tasks: BTreeSet::new(),
            uncertain: Cell::new(false),
        }
    }

    // Never include script bytes, command output, or seed diagnostics in panic text.
    fn run(&self, program: &str, args: &[&str], input: String) -> String {
        assert!(
            !self.uncertain.get(),
            "capped filesystem command outcome is uncertain"
        );
        self.uncertain.set(true);
        let output = fixture_command(program, args)
            .run_supervised_secret(
                zeroize::Zeroizing::new(input.into_bytes()),
                SupervisionLimits::new(262144, 8192, Duration::from_secs(120)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap_or_else(|_| panic!("capped filesystem command failed; output withheld"));
        assert!(
            output.termination == SupervisedTermination::Natural
                && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
            "capped filesystem command failed; termination={:?}, process={:?}; output withheld",
            output.termination,
            output.process
        );
        let result = String::from_utf8(output.stdout)
            .unwrap_or_else(|_| panic!("capped filesystem output was not text; output withheld"));
        self.uncertain.set(false);
        result.trim().to_owned()
    }

    fn node(&self, script: &str, args: &[&str]) -> String {
        let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
        let mut command = vec![
            "--context",
            &context,
            "exec",
            "-i",
            &self.docker,
            "sh",
            "-s",
            "--",
            &self.mount_namespace,
        ];
        command.extend_from_slice(args);
        self.run(
            "docker",
            &command,
            format!("set -eu\ntest \"$(readlink /proc/1/ns/mnt)\" = \"$1\"; shift\n{script}\n"),
        )
    }

    fn patch(&self, patch: Value) {
        let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
        let config = setting("SPACESUIT_K8S_TEST_KUBECONFIG");
        self.run(
            "kubectl",
            &[
                "--kubeconfig",
                &config,
                "--context",
                &context,
                "patch",
                "statefulset",
                &self.workload,
                "-n",
                &self.namespace,
                "--type=json",
                "--patch",
                &patch.to_string(),
            ],
            String::new(),
        );
    }

    fn binding(&self) {
        assert_eq!(
            node_observation(&self.node)["metadata"]["uid"],
            self.node_uid
        );
        let pvc = kubectl(&["get", "pvc", &self.claim, "-n", &self.namespace]);
        let pv = kubectl(&["get", "pv", &self.volume]);
        assert!(
            pvc["metadata"]["uid"] == self.claim_uid && pvc["spec"]["volumeName"] == self.volume
        );
        assert!(
            pv["metadata"]["uid"] == self.volume_uid
                && pv["spec"]["claimRef"]["uid"] == self.claim_uid
                && pv["spec"]["hostPath"]["path"] == self.path
        );
        let sts = kubectl(&["get", "statefulset", &self.workload, "-n", &self.namespace]);
        assert_eq!(sts["metadata"]["uid"], self.workload_uid);
    }

    pub(super) fn remember_tasks(&mut self) {
        let pod_name = format!("{}-0", self.workload);
        let pod = kubectl(&[
            "get",
            "pod",
            &pod_name,
            "-n",
            &self.namespace,
            "--ignore-not-found",
        ]);
        if !pod.is_null() {
            assert!(
                pod["metadata"]["ownerReferences"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|owner| owner["uid"] == self.workload_uid && owner["controller"] == true)
            );
            assert_eq!(pod["spec"]["nodeName"], self.node);
        }
        // The peer Controller/Hub may remain running in the same namespace.
        // Keep every incarnation of this exact StatefulSet's sole Pod only.
        let ids = self.node("crictl ps -a --no-trunc --label \"io.kubernetes.pod.namespace=$1\" --label \"io.kubernetes.pod.name=$2\" -q; crictl pods --no-trunc --namespace \"^$1$\" --name \"^$2$\" -q", &[&self.namespace, &pod_name]);
        for id in ids.lines() {
            assert!(id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()));
            self.tasks.insert(id.to_owned());
        }
    }

    pub(super) fn quiescent(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            self.remember_tasks();
            let pods = kubectl(&["get", "pods", "-n", &self.namespace]);
            let writers = pods["items"].as_array().unwrap().iter().any(|pod| {
                pod["spec"]["volumes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|v| v["persistentVolumeClaim"]["claimName"] == self.claim)
            });
            let tasks = self.node(
                "ctr --address /run/k3s/containerd/containerd.sock -n k8s.io tasks list",
                &[],
            );
            if !writers
                && !tasks
                    .lines()
                    .filter_map(|line| line.split_whitespace().next())
                    .any(|id| self.tasks.contains(id))
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "capped filesystem still has possible writers"
            );
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    fn guard_image(&self) {
        self.node("test -d \"$1\"; test ! -L \"$1\"; test \"$(stat -c %d:%i \"$1\")\" = \"$2\"; test -f \"$1/disk\"; test ! -L \"$1/disk\"; test \"$(stat -c %d:%i \"$1/disk\")\" = \"$3\"; test \"$(stat -c %s \"$1/disk\")\" = 4294967296; test \"$(stat -c %b \"$1/disk\")\" -ge 8388608", &[&self.directory, self.directory_id.as_deref().unwrap(), self.image_id.as_deref().unwrap()]);
    }

    fn guard_loop(&self) {
        self.guard_image();
        self.node("test -b \"$1\"; test \"$(cat /sys/class/block/${1##*/}/loop/backing_file)\" = \"$2/disk\"; test \"$(cat /sys/class/block/${1##*/}/dev)\" = \"$3\"", &[self.loop_device.as_deref().unwrap(), &self.directory, &self.device]);
        if let Some((path, id)) = &self.mounted {
            self.node("awk -v p=\"$1\" -v d=\"$2\" -v id=\"$3\" '$5==p {if($3!=d || $1!=id) exit 1; n++} END {if(n!=1) exit 1}' /proc/self/mountinfo", &[path, &self.device, id]);
        }
    }

    fn mount(&mut self, path: String) {
        // Mark outcome uncertain until the exact resulting mount is captured.
        let id = self.node("mount -t ext4 \"$1\" \"$2\"; awk -v p=\"$2\" -v d=\"$3\" '$5==p {for(i=7;i<=NF;i++) if($i==\"-\") {if($3!=d || $(i+1)!=\"ext4\") exit 1; print $1; n++}} END {if(n!=1) exit 1}' /proc/self/mountinfo", &[self.loop_device.as_deref().unwrap(), &path, &self.device]);
        self.mounted = Some((path, id));
    }

    fn unmount(&mut self) {
        if let Some((path, id)) = &self.mounted {
            self.guard_loop();
            self.node("awk -v p=\"$1\" -v d=\"$2\" -v id=\"$3\" '$3==d {n++; if($1!=id || $5!=p) bad=1} END {if(n!=1 || bad) exit 1}' /proc/self/mountinfo; umount \"$1\"; awk -v d=\"$2\" '$3==d {found=1} END {exit found}' /proc/self/mountinfo", &[path, &self.device, id]);
            self.mounted = None;
        }
    }

    pub(super) fn prepare(&mut self) {
        self.binding();
        self.quiescent();
        let sts = kubectl(&["get", "statefulset", &self.workload, "-n", &self.namespace]);
        assert!(
            sts["spec"]["replicas"] == 0 && sts["spec"]["template"]["spec"]["nodeName"].is_null()
        );
        self.patch(json!([
            {"op":"test","path":"/metadata/uid","value":self.workload_uid},
            {"op":"test","path":"/metadata/resourceVersion","value":sts["metadata"]["resourceVersion"]},
            {"op":"add","path":"/spec/template/spec/nodeName","value":self.node}
        ]));
        self.original_id = self.node("test \"$(readlink -f \"$1\")\" = \"$1\"; test -d \"$1\"; test \"$(du -sk \"$1\" | awk '{print $1}')\" -lt 3145728; test \"$(df -Pk /var/lib/spacesuit-shared | awk 'NR==2 {print $4}')\" -ge 5242880; test -c /dev/loop-control; grep -qw ext4 /proc/filesystems; stat -c %d:%i \"$1\"", &[&self.path]);
        self.directory_id = Some(self.node("umask 077; test ! -e \"$1\"; test ! -L \"$1\"; mkdir \"$1\"; mkdir \"$1/mnt\"; stat -c %d:%i \"$1\"", &[&self.directory]));
        self.image_id = Some(self.node("umask 077; set -C; : > \"$1/disk\"; dd if=/dev/zero of=\"$1/disk\" bs=1048576 count=4096 2>/dev/null; sync \"$1/disk\"; mke2fs -F -b 4096 -m 0 \"$1/disk\" >/dev/null 2>&1; sync \"$1/disk\"; stat -c %d:%i \"$1/disk\"", &[&self.directory]));
        self.guard_image();
        self.loop_device = Some(self.node("losetup --find --show \"$1/disk\"", &[&self.directory]));
        self.device = self.node(
            "cat /sys/class/block/${1##*/}/dev",
            &[self.loop_device.as_deref().unwrap()],
        );
        self.guard_loop();
        self.mount(format!("{}/mnt", self.directory));
        self.node("test \"$(stat -c %d:%i \"$1\")\" = \"$3\"; cp -a \"$1/.\" \"$2/mnt/\"; sync -f \"$2/mnt\"", &[&self.path, &self.directory, &self.original_id]);
        self.unmount();
        self.mount(self.path.clone());
    }

    pub(super) fn verify(&mut self, project: &Id) {
        self.binding();
        self.guard_loop();
        self.remember_tasks();
        let pod = kubectl(&[
            "get",
            "pod",
            &format!("{}-0", self.workload),
            "-n",
            &self.namespace,
        ]);
        assert_eq!(pod["spec"]["nodeName"], self.node);
        exec(
            project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; awk -v d=\"$1\" '$5==\"/workspace\" || $5==\"/home\" {if($3!=d) exit 1; n++} END {if(n!=2) exit 1}' /proc/self/mountinfo",
                "verify-capped-filesystem",
                &self.device,
            ],
            true,
        );
    }

    pub(super) fn fill(&mut self) {
        self.binding();
        self.guard_loop();
        self.quiescent();
        self.fill_mounted();
    }

    pub(super) fn verify_running(&mut self, fixture: &InstalledFixture, component: &str) {
        self.binding();
        self.guard_loop();
        self.remember_tasks();
        let namespace = if component == "environment" {
            &fixture.deployment.workload_namespace
        } else {
            &fixture.deployment.system_namespace
        };
        let pod = fixture
            .client
            .select_pod(
                &fixture.deployment,
                namespace,
                &spacesuit_provider_kubernetes::ObjectName::new(format!("{}-0", self.workload))
                    .unwrap(),
                &spacesuit_provider_kubernetes::ObjectName::new(component).unwrap(),
            )
            .unwrap();
        assert_eq!(pod.node_name, self.node);
        let path = if component == "environment" {
            "/workspace"
        } else {
            "/var/lib/spacesuit"
        };
        let checked = self.node(
            r#"task() { ctr --address /run/k3s/containerd/containerd.sock --namespace k8s.io tasks list | awk -v id="$1" '$1==id && $3=="RUNNING" {print $2; n++} END {if(n!=1) exit 1}'; }
pid=$(task "$1")
exec 4<"/proc/$pid"
start=$(sed 's/.*) //' /proc/self/fd/4/stat | awk '{print $20}')
mountns=$(stat -Lc '%d:%i' /proc/self/fd/4/ns/mnt)
awk -v d="$2" -v p="$3" '$5==p {if($3!=d) exit 1; n++} END {if(n!=1) exit 1}' /proc/self/fd/4/mountinfo
test "$(task "$1")" = "$pid"
test "$(sed 's/.*) //' "/proc/$pid/stat" | awk '{print $20}')" = "$start"
test "$(stat -Lc '%d:%i' "/proc/$pid/ns/mnt")" = "$mountns""#,
            &[
                pod.container_id.strip_prefix("containerd://").unwrap(),
                &self.device,
                path,
            ],
        );
        assert!(checked.is_empty());
        fixture.client.check_pod(&fixture.deployment, &pod).unwrap();
    }

    pub(super) fn fill_running(&mut self, fixture: &InstalledFixture, component: &str) {
        self.verify_running(fixture, component);
        self.fill_mounted();
        self.verify_running(fixture, component);
    }

    fn fill_mounted(&mut self) {
        assert_eq!(self.mounted.as_ref().unwrap().0, self.path);
        assert!(self.filler_id.is_none());
        self.filler_id = Some(self.node(
            r#"test ! -e "$2"; test ! -L "$2"; (umask 077; set -C; : > "$2")
if dd if=/dev/zero of="$2" bs=1048576 2>/dev/null; then exit 1; fi
# A failed large write can leave free filesystem blocks. Append block-sized
# writes; capture stderr before redirecting stdout into the owned filler.
# The post-flush free count can be nonzero after ENOSPC. Observe it after
# each flush before declaring the store full.
for attempt in 1 2 3 4 5 6 7 8 9 10; do
    if diagnostic=$(dd if=/dev/zero bs=4096 2>&1 >> "$2"); then exit 1; fi
    case "$diagnostic" in *"No space left on device"*) ;; *) exit 1;; esac
    sync -f "$1"
    test "$(df -Pk "$1" | awk 'NR==2 {print $4}')" != 0 || break
done
test "$(df -Pk "$1" | awk 'NR==2 {print $4}')" = 0
test "$(df -Pk /var/lib/spacesuit-shared | awk 'NR==2 {print $4}')" -ge 1048576
stat -c %d:%i "$2""#,
            &[&self.path, &self.filler],
        ));
    }

    pub(super) fn free_filler(&mut self) {
        self.binding();
        self.guard_loop();
        self.remember_tasks();
        self.node(
            "test \"$(df -Pk \"$1\" | awk 'NR==2 {print $4}')\" = 0",
            &[&self.path],
        );
        self.restore_space();
    }

    pub(super) fn restore_space(&mut self) {
        self.assert_certain();
        if let Some(identity) = &self.filler_id {
            self.binding();
            self.guard_loop();
            self.node("test ! -L \"$2\"; test \"$(stat -c %d:%i \"$2\")\" = \"$3\"; rm -- \"$2\"; sync -f \"$1\"",
                &[&self.path, &self.filler, identity]);
            self.filler_id = None;
        }
    }

    pub(super) fn digest(&self, relative: &str) -> String {
        assert!(
            !relative.starts_with('/')
                && relative
                    .split('/')
                    .all(|part| !matches!(part, "" | "." | ".."))
        );
        self.binding();
        self.guard_loop();
        self.node(
            "test -f \"$1/$2\"; test ! -L \"$1/$2\"; sha256sum \"$1/$2\" | cut -d' ' -f1",
            &[&self.path, relative],
        )
    }

    // Controller removal reopens this store after retained shutdown. Preserve
    // that latest state rather than exposing the pre-test underlay snapshot.
    pub(super) fn restore_underlay(&mut self) {
        self.assert_certain();
        if self.loop_device.is_none() {
            return;
        }
        assert!(
            self.mounted
                .as_ref()
                .is_some_and(|(path, _)| path == &self.path)
        );
        self.binding();
        self.quiescent();
        self.unmount();
        self.mount(format!("{}/mnt", self.directory));
        self.guard_loop();
        self.node(
            r#"test "$(readlink -f "$1")" = "$1"
test "$(stat -c %d:%i "$1")" = "$3"
awk -v p="$1" '$5==p || index($5,p"/")==1 {found=1} END {exit found}' /proc/self/mountinfo
test "$(du -sk "$2/mnt" | awk '{print $1}')" -lt 3145728
test "$(df -Pk "$1" | awk 'NR==2 {print $4}')" -ge 4194304
find "$1" -mindepth 1 -maxdepth 1 -exec rm -rf -- '{}' +
cp -a "$2/mnt/." "$1/"
sync -f "$1"
diff -r "$2/mnt" "$1"
test "$(stat -c %d:%i "$1")" = "$3""#,
            &[&self.path, &self.directory, &self.original_id],
        );
        self.unmount();
    }

    pub(super) fn detach(&mut self) {
        self.assert_certain();
        self.binding();
        self.quiescent();
        self.unmount();
        if let Some(device) = &self.loop_device {
            self.guard_loop();
            self.node("losetup -d \"$1\"; for attempt in 1 2 3 4 5; do test -e /sys/class/block/${1##*/}/loop/backing_file || exit 0; sleep 1; done; exit 1", &[device]);
            self.loop_device = None;
        }
        if !self.original_id.is_empty() {
            self.node(
                "test \"$(stat -c %d:%i \"$1\")\" = \"$2\"",
                &[&self.path, &self.original_id],
            );
        }
    }

    // Only after public full removal; until then the image contains recovery data.
    pub(super) fn delete_image(&mut self) {
        assert!(!self.uncertain.get() && self.mounted.is_none() && self.loop_device.is_none());
        if self.image_id.is_some() {
            self.guard_image();
            self.node("rm -- \"$1/disk\"", &[&self.directory]);
            self.image_id = None;
        }
        if let Some(identity) = &self.directory_id {
            self.node("test ! -L \"$1\"; test \"$(stat -c %d:%i \"$1\")\" = \"$2\"; rmdir \"$1/mnt\"; rmdir \"$1\"", &[&self.directory, identity]);
            self.directory_id = None;
        }
    }

    pub(super) fn recovery(&self) {
        eprintln!(
            "capped filesystem preserved: {}",
            json!({
                "node":self.node,"nodeUid":self.node_uid,"docker":self.docker,"mountNamespace":self.mount_namespace,
                "pvcUid":self.claim_uid,"pvUid":self.volume_uid,"directory":self.directory,
                "directoryInode":self.directory_id,"imageInode":self.image_id,"underlayInode":self.original_id,"loop":self.loop_device,
                "device":self.device,"mount":self.mounted,"uncertain":self.uncertain.get()
            })
        );
    }

    pub(super) fn pinned_node(&self) -> &str {
        &self.node
    }

    pub(super) fn assert_certain(&self) {
        assert!(
            !self.uncertain.get(),
            "uncertain capped filesystem effect; preserve resources"
        );
    }
}
