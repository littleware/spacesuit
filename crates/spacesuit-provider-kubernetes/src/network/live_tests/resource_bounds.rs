//! K20: actual primary CPU throttling and bounded tmpfs exhaustion/recovery.
//! These mounted tmpfs caps do not stand in for ephemeral-storage limits.
use super::*;
use crate::{KubernetesResourceSet, KubernetesRuntimeProvider};
use spacesuit_core::{
    backend::{
        ContainerImage, DevContainerAttachIdentity, RuntimeEffect, RuntimeResources,
        RuntimeWorkspaceRequest, removal_preview,
    },
    configuration::{ConfigurationDocument, ResolvedPlan},
    network_control::{KubernetesProgramDisposition, KubernetesProgramState},
    operations::{DestructiveOperation, DurabilityScope},
    projections::PreparedProjectionSet,
};
use zeroize::Zeroizing;

fn unavailable() -> crate::KubernetesError {
    crate::KubernetesError::new(
        crate::KubernetesReason::StateIncompatible,
        "installed resource bound or recovery was not observed",
    )
}

struct Work {
    provider: KubernetesRuntimeProvider,
    plan: ResolvedPlan,
    resources: KubernetesResourceSet,
}

impl Work {
    fn create(
        client: &KubernetesClient,
        deployment: &Deployment,
        image: &ImagePin,
    ) -> Result<Self, crate::KubernetesError> {
        let document = json!({"schema_version":"1","project":{"name":"resource-bound-work"},"runtime":"qualification","workspace":{"mode":"local-only"},"container":{"engine":{"host":"deny","private":{"enabled":false}}},"network":{"mode":"default-allow"}});
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&document).unwrap())
                .unwrap()
                .with_kubernetes_backend(&deployment.backend_configuration()?)
                .unwrap();
        let sources = client.prepare_source_bindings(deployment, &[])?;
        let discovery = client.discover_runtime(deployment)?;
        let binding = discovery.plan_binding(deployment, &sources)?;
        let plan = compile_environment_plan(&configuration, &discovery, &binding);
        let request = RuntimeWorkspaceRequest {
            image_root_layout: (!configuration.network_control_enabled())
                .then(|| fixture_image_layout(image.as_str())),
            workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
            configuration,
            codex_egress: None,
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
        let provider = KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?;
        let operation = Id::new("create-resource-bound-work").unwrap();
        let response = provider
            .realize_environment(
                &RuntimeEffect::new(&operation, "realize", &plan).unwrap(),
                &request,
            )
            .map_err(|error| crate::KubernetesError {
                reason: crate::KubernetesReason::StateIncompatible,
                detail: "resource-bound work admission failed",
                may_have_mutated: error.may_have_mutated,
            })?;
        response
            .envelope
            .validate_integrity(&response.extension)
            .unwrap();
        let resources = response.payload.ok_or_else(unavailable)?;
        // This fixture executes bounded API-exec work on the admitted boot.
        assert!(
            resources
                .physical()
                .is_some_and(|physical| physical.supports_boot_admission())
        );
        assert!(resources.admission_snapshot().is_some_and(|snapshot| {
            snapshot.observation == spacesuit_core::host_control::AdmissionObservation::Healthy
        }));
        assert!(resources.mode() == crate::PrivilegeMode::Default);
        Ok(Self {
            provider,
            plan,
            resources,
        })
    }

    fn check(&self, stage: &str) -> Result<(), crate::KubernetesError> {
        // observe_environment performs fresh engine program readback as well as
        // checking the real primary, admission, volume and protection facts.
        let observed = self.provider.observe_environment(&self.resources)?;
        assert!(
            observed
                .physical()
                .is_some_and(|physical| physical.supports_boot_admission())
                && observed.admission_snapshot().is_some_and(|snapshot| {
                    snapshot.observation
                        == spacesuit_core::host_control::AdmissionObservation::Healthy
                }),
            "resource stimulus lost admission"
        );
        let before = self.resources.physical().ok_or_else(unavailable)?;
        let after = observed.physical().ok_or_else(unavailable)?;
        assert!(
            after.pod_uid == before.pod_uid
                && after.container_id == before.container_id
                && after.restart_count == before.restart_count
                && after.primary.admission_nonce_digest == before.primary.admission_nonce_digest
                && after.primary.supervisor_identity_digest
                    == before.primary.supervisor_identity_digest,
            "resource stimulus changed the admitted primary boot"
        );
        assert!(
            after.storage == before.storage,
            "resource stimulus changed storage identity"
        );
        assert!(
            after.security == before.security,
            "resource stimulus changed primary protection"
        );
        assert!(
            after.network.program_state == KubernetesProgramState::Matched
                && after.network.program_disposition == KubernetesProgramDisposition::Installed
                && after.network.program_digest == before.network.program_digest
                && after.network.binding == before.network.binding,
            "resource stimulus changed installed network protection"
        );
        eprintln!("K20: {stage}: same primary boot/storage and fresh installed network protection");
        Ok(())
    }

    fn remove(&self) -> Result<(), crate::KubernetesError> {
        let stop = Id::new("stop-resource-bound-work").unwrap();
        let stopped = self.provider.stop_environment(
            &RuntimeEffect::new(&stop, "stop", &self.plan).unwrap(),
            &self.resources,
        )?;
        let preview = removal_preview(
            DestructiveOperation::Remove,
            &stopped,
            self.plan.fingerprint(),
            vec![
                DurabilityScope::Compute,
                DurabilityScope::Workspace,
                DurabilityScope::CodexSession,
                DurabilityScope::Engine,
            ],
        )
        .map_err(|_| unavailable())?;
        let operation = Id::new("remove-resource-bound-work").unwrap();
        self.provider.remove_environment_resources(
            &RuntimeEffect::new(&operation, "remove", &self.plan).unwrap(),
            &stopped,
            &preview,
            operation.clone(),
        )?;
        if !self.provider.remaining_resources(&stopped)?.is_empty() {
            return Err(unavailable());
        }
        Ok(())
    }
}

fn cpu_bound(
    client: &KubernetesClient,
    deployment: &Deployment,
    work: &Work,
) -> Result<(), crate::KubernetesError> {
    assert_eq!(deployment.resources.environment.cpu_limit_milli, 2000);
    let output = super::workspace::execute(
        client,
        deployment,
        &work.resources,
        &[
            "/usr/bin/timeout",
            "--kill-after=2s",
            "25s",
            "/bin/sh",
            "-c",
            r#"set -eu
test "$(stat -f -c %T /sys/fs/cgroup)" = cgroup2fs
group=$(stat -Lc '%d:%i' /sys/fs/cgroup)
membership=$(cat /proc/self/cgroup)
test "$membership" = '0::/'
own_group() { awk -v pid="$$" '$1 == pid { found=1 } END { if (!found) exit 1 }' /sys/fs/cgroup/cgroup.procs; }
own_group
boot=$(sed 's/.*) //' /proc/1/stat | awk '{print $20}')
set -- $(cat /sys/fs/cgroup/cpu.max)
test "$#" -eq 2 && test "$1" -eq "$((2 * $2))"
value() { awk -v key="$1" '$1 == key { print $2; found++ } END { if (found != 1) exit 1 }' /sys/fs/cgroup/cpu.stat; }
usage=$(value usage_usec)
count=$(value nr_throttled)
throttled=$(value throttled_usec)
pids=
trap 'for pid in $pids; do wait "$pid" 2>/dev/null || :; done' EXIT HUP INT TERM
for worker in 1 2 3 4; do
  /usr/bin/timeout --kill-after=2s 15s /bin/sh -c 'i=0; while :; do i=$(((i + 1) % 1000000)); done' &
  pids="$pids $!"
done
for pid in $pids; do
  status=0
  wait "$pid" || status=$?
  test "$status" -eq 124
done
pids=
trap - EXIT HUP INT TERM
test "$(stat -Lc '%d:%i' /sys/fs/cgroup)" = "$group"
test "$(cat /proc/self/cgroup)" = "$membership"
own_group
test "$(sed 's/.*) //' /proc/1/stat | awk '{print $20}')" = "$boot"
used=$(($(value usage_usec) - usage))
events=$(($(value nr_throttled) - count))
delayed=$(($(value throttled_usec) - throttled))
test "$used" -gt 0 && test "$events" -gt 0 && test "$delayed" -gt 0
sum=0; i=0
while test "$i" -lt 1000; do i=$((i + 1)); sum=$((sum + i)); done
set -C
printf '%s\n' "$sum" > /workspace/.spacesuit-cpu-recovered
set +C
sync /workspace/.spacesuit-cpu-recovered
test "$(cat /workspace/.spacesuit-cpu-recovered)" = 500500
printf 'cpu-quota-milli=2000 usage-usec=%s throttled-events=%s throttled-usec=%s useful-sum=500500\n' "$used" "$events" "$delayed"
"#,
        ],
        Zeroizing::default(),
    )?;
    let receipt = std::str::from_utf8(&output).map_err(|_| unavailable())?;
    assert!(
        receipt.starts_with("cpu-quota-milli=2000 ") && receipt.ends_with(" useful-sum=500500\n")
    );
    eprintln!("K20: {}", receipt.trim_end());
    work.check("CPU throttling and useful-work recovery")
}

// Called with fd 8 held on the verified tmpfs. Only this exclusive directory's
// inode-bound file is written or removed, including on an unsuccessful probe.
const SCRATCH: &str = r#"
base=/proc/self/fd/8
test "$(stat -f -c %T "$base")" = tmpfs
test "$(($(stat -f -c %b "$base") * $(stat -f -c %S "$base")))" -eq "$capacity"
case_dir="$base/.spacesuit-resource-bound"
test ! -e "$case_dir" && test ! -L "$case_dir"
mkdir -m 700 "$case_dir"
exec 7<"$case_dir"
directory=$(stat -Lc '%d:%i' /proc/self/fd/7)
file=/proc/self/fd/7/fill
file_id=
cleanup() {
  result=$?
  trap - EXIT HUP INT TERM
  if test -n "$file_id"; then
    if test ! -L "$file" && test "$(stat -Lc '%d:%i' "$file")" = "$file_id"; then rm -- "$file"; else result=1; fi
  fi
  if test ! -L "$case_dir" && test "$(stat -Lc '%d:%i' "$case_dir")" = "$directory"; then rmdir -- "$case_dir"; else result=1; fi
  exit "$result"
}
trap cleanup EXIT HUP INT TERM
set -C
: > "$file"
set +C
file_id=$(stat -Lc '%d:%i' "$file")
status=0
message=$(LC_ALL=C dd if=/dev/zero of="$file" bs=1048576 count="$((capacity / 1048576 + 1))" conv=fsync 2>&1) || status=$?
test "$status" -ne 0
case "$message" in *'No space left on device'*) ;; *) exit 1;; esac
test ! -L "$file" && test "$(stat -Lc '%d:%i' "$file")" = "$file_id"
written=$(stat -Lc %s "$file")
test "$written" -gt 0 && test "$written" -le "$capacity"
printf '%s\n' scratch-recovered > "$file"
sync "$file"
test "$(cat "$file")" = scratch-recovered
test "$(stat -Lc '%d:%i' "$file")" = "$file_id"
printf 'scratch-capacity-bytes=%s written-before-enospc=%s recovery=passed\n' "$capacity" "$written"
"#;

fn primary_scratch(
    client: &KubernetesClient,
    deployment: &Deployment,
    work: &Work,
) -> Result<(), crate::KubernetesError> {
    for (mount, capacity) in [("/run", "67108864"), ("/tmp", "268435456")] {
        let script = format!(
            r#"set -eu
test -d "$1" && test ! -L "$1"
awk -v path="$1" '$5 == path {{ for (i=6; i<=NF; i++) if ($i == "-" && $(i+1) == "tmpfs") found++ }} END {{ if (found != 1) exit 1 }}' /proc/self/mountinfo
exec 8<"$1"
root=$(stat -Lc '%d:%i' /proc/self/fd/8)
capacity=$2
{SCRATCH}
test "$(stat -Lc '%d:%i' "$1")" = "$root"
"#
        );
        let output = super::workspace::execute(
            client,
            deployment,
            &work.resources,
            &[
                "sudo",
                "-n",
                "/usr/bin/timeout",
                "--kill-after=2s",
                "25s",
                "/bin/sh",
                "-c",
                &script,
                "scratch-check",
                mount,
                capacity,
            ],
            Zeroizing::default(),
        )?;
        let receipt = std::str::from_utf8(&output).map_err(|_| unavailable())?;
        assert!(
            receipt.starts_with(&format!("scratch-capacity-bytes={capacity} "))
                && receipt.ends_with(" recovery=passed\n")
        );
        eprintln!("K20: primary {mount}: {}", receipt.trim_end());
        work.check("primary scratch exhaustion and recovery")?;
    }
    Ok(())
}

fn engine_scratch(
    client: &KubernetesClient,
    deployment: &Deployment,
    work: &Work,
) -> Result<(), crate::KubernetesError> {
    let physical = work.resources.physical().ok_or_else(unavailable)?;
    let engine = client.network_engine_on_node(deployment, &physical.node_name)?;
    let executable = client.network_engine_executable(deployment, &engine)?;
    let context = std::env::var("SPACESUIT_K8S_DOCKER_CONTEXT").unwrap();
    assert!(engine.node_name.starts_with(&format!(
        "k3d-{}-",
        std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
    )));
    let node = private_command(
        "select owned scratch witness node",
        &[
            "--context",
            &context,
            "inspect",
            "--format",
            "{{.Id}}",
            &engine.node_name,
        ],
        Zeroizing::default(),
    );
    let node = node.trim();
    assert!(node.len() == 64 && node.bytes().all(|byte| byte.is_ascii_hexdigit()));
    // Distroless engine: this bounded node-side writer proves the mounted cap,
    // not engine-cgroup memory charging. No helper image or Pod is introduced.
    let script = format!(
        r#"set -eu
task() {{ ctr --address /run/k3s/containerd/containerd.sock --namespace k8s.io tasks list | awk -v id="$1" '$1 == id && $3 == "RUNNING" {{ print $2; found++ }} END {{ if (found != 1) exit 1 }}'; }}
pid=$(task "$1")
exec 4<"/proc/$pid"
start=$(sed 's/.*) //' /proc/self/fd/4/stat | awk '{{print $20}}')
exec 9</proc/self/fd/4/root
root=$(stat -Lc '%d:%i' /proc/self/fd/9)
mountns=$(stat -Lc '%d:%i' /proc/self/fd/4/ns/mnt)
current() {{
  test "$(task "$1")" = "$pid"
  test "$(sed 's/.*) //' /proc/self/fd/4/stat | awk '{{print $20}}')" = "$start"
  test "$(stat -Lc '%d:%i' /proc/self/fd/4/root)" = "$root"
  test "$(stat -Lc '%d:%i' /proc/self/fd/4/ns/mnt)" = "$mountns"
}}
current "$1"
test -d /proc/self/fd/9/run && test ! -L /proc/self/fd/9/run
test -d /proc/self/fd/9/run/spacesuit && test ! -L /proc/self/fd/9/run/spacesuit
awk '$5 == "/run/spacesuit" {{ for (i=6; i<=NF; i++) if ($i == "-" && $(i+1) == "tmpfs") found++ }} END {{ if (found != 1) exit 1 }}' /proc/self/fd/4/mountinfo
exec 8</proc/self/fd/9/run/spacesuit
scratch=$(stat -Lc '%d:%i' /proc/self/fd/8)
capacity=16777216
{SCRATCH}
test "$(stat -Lc '%d:%i' /proc/self/fd/9/run/spacesuit)" = "$scratch"
current "$1"
"#
    );
    let output = private_command(
        "bounded exact engine scratch exhaustion",
        &[
            "--context",
            &context,
            "exec",
            node,
            "timeout",
            "-k",
            "2",
            "25",
            "sh",
            "-c",
            &script,
            "engine-scratch-check",
            engine.container_id.strip_prefix("containerd://").unwrap(),
        ],
        Zeroizing::default(),
    );
    assert!(
        output.starts_with("scratch-capacity-bytes=16777216 ")
            && output.ends_with(" recovery=passed\n")
    );
    client.check_pod(deployment, &engine)?;
    assert_eq!(
        client.network_engine_on_node(deployment, &physical.node_name)?,
        engine
    );
    assert_eq!(
        client.network_engine_executable(deployment, &engine)?,
        executable
    );
    eprintln!("K20: engine mounted tmpfs: {}", output.trim_end());
    work.check("engine scratch exhaustion and fresh program readback")
}

#[test]
#[ignore = "requires the explicit owned k3d cell and current provider image pins"]
fn installed_cpu_and_tmpfs_bounds_preserve_useful_work() {
    let (client, facts, mut deployment, mut cleanup) = installed_engine_fixture("resource-check");
    deployment.storage.environment_gib = 8;
    let mut work = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.prepare_storage(&deployment)?;
        let image = ImagePin::new(std::env::var("SPACESUIT_K8S_NETWORK_TEST_IMAGE").unwrap())?;
        deployment.default_runtime.qualification_digest = client.qualify_installation(
            &deployment,
            &facts,
            &image,
            &Id::new("qualify-resource-bounds").unwrap(),
        )?;
        work = Some(Work::create(&client, &deployment, &image)?);
        let work = work.as_ref().unwrap();
        work.check("before resource stimulus")?;
        cpu_bound(&client, &deployment, work)?;
        primary_scratch(&client, &deployment, work)?;
        engine_scratch(&client, &deployment, work)?;
        let output = super::workspace::execute(
            &client,
            &deployment,
            &work.resources,
            &[
                "/bin/sh",
                "-c",
                "test \"$(cat /workspace/.spacesuit-cpu-recovered)\" = 500500 && printf 'useful-work-retained\\n'",
            ],
            Zeroizing::default(),
        )?;
        assert_eq!(output, b"useful-work-retained\n");
        Ok::<_, crate::KubernetesError>(())
    }));
    let removed = (|| {
        if let Some(work) = work.as_ref() {
            work.remove()?;
        }
        let installation = client.installation_removal_targets(&deployment)?;
        let nodes = client.node_removal_targets(&deployment)?;
        client.set_installation_removing(&deployment, true)?;
        client.remove_installation_claims(&deployment, &installation)?;
        client.remove_node_files(&deployment, &nodes)?;
        client.stop_node_engine(&deployment, &nodes.engine_uid)
    })();
    if let Err(error) = removed {
        cleanup.namespaces.clear();
        panic!("resource fixture cleanup incomplete; exact installation retained: {error}");
    }
    cleanup.finish_with_storage(&deployment);
    match result {
        Ok(result) => result.expect("installed CPU and scratch bounds failed"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}
