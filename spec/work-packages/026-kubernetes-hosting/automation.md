# WP-026 automatic local qualification

Every acceptance assertion runs automatically on local k3d, including real-client
and administrator actions. A missing automatic path is BLOCKED. The runbook is
the required behavior of the future implementation, not evidence that it ran.

## Local clusters and bounded fixtures

Use one disposable k3d cluster with one K3s server and two agents on the local
Docker-compatible engine. The first cell uses Kubernetes 1.36, Linux amd64 workers
and Windows native clients. Pin the actual k3d/K3s/runtime/kernel/image versions
before a run. Additional advertised minors, architectures and native platforms
need separately qualified complete cells. No VM reference environment is required.

K28 additionally uses one temporary single-server k3d target with no Spacesuit or
storage add-on, on the same local engine. Grant only its synthetic ConfigMap
namespace and remove that exact target afterward. Include this one-container
increment in the preflight budget; another hosting namespace cannot prove an
external-cluster boundary.

Use K3s's bundled Flannel/kube-proxy and disable its NetworkPolicy controller.
Pin actual versions and prove routed, bridged and Service-translated packet paths
against the namespace program. An accepted NetworkPolicy or plugin name is not
evidence. Do not add another CNI as an unreviewed fallback.

Place system/policy components on the server and use both agents for the fenced
move. Install the namespace-engine DaemonSet on every eligible workload node;
there is no strong-only node pool. System, workloads and engine use three private
product namespaces. Storage infrastructure is outside Controller authority.
Two projects, at most three environments and small synthetic files are enough.
Do not add a registry, telemetry stack or evidence store.

Storage qualification must identify an actual CSI fixture providing RWOP,
idmapped ext4/xfs mounts, SQLite WAL/fsync/rename/locking and positively fenced
reattachment between workers. Shared live input claims additionally need exact
ROX/RWX and upstream authentication file-write semantics. NFS cannot serve
default user-namespace or Codex-home claims. The single-node local-path mechanism
probe does not establish RWOP or cross-node recovery. A suitable bounded local
CSI fixture remains an explicit T001 blocker until selected and proven; no
driver, server or large storage stack is implied by this document.

Before creating infrastructure, compare available local CPU/RAM/disk with the
sum of the reviewed manifest limits. Stop for owner direction if the footprint
is disproportionate. K25 measures product cost separately from K3s/CSI overhead.
Keep a small private inventory of exact created container/volume/object UIDs and
clean up only those identities. Retain no data archive or raw evidence corpus.

## Automatic execution and proof

| Surface | Automatic action | Required observable |
|---|---|---|
| Unedited init | Initialize/register/launch without changing generated files | Real Codex edit/test, sudo package install, Docker build/run/Compose/localhost, protected-target denial |
| Lifecycle, storage and operations | Existing CLI/API, common conformance and bounded faults | Typed outcomes, authoritative identities, actual file/test result and exact cleanup |
| Official Codex CLI | `spacesuit codex` and its supported resume path | Real changed file, independent test and actual upstream thread ID |
| Managed app-server | Existing real session driver and thread/read/resume | Same managed thread, second useful edit and no duplicate process/turn |
| Desktop, VS Code, Slack and phone | Real installed/authenticated client via supported UI automation | Same visible task/file, actual edit/test and each client's reconnect/interrupt behavior |
| Administration | Published install, TLS maintenance, quiescence, backup/restore and removal | Retained claims/identity, rejected old authority and unchanged foreign canaries |

Headless `spacesuit codex` uses `codex exec`; it cannot prove the managed
app-server or a GUI journey. Pin the upstream event/resume format. A wrapper ID
is not a Codex thread ID. A mock, bot echo or direct protocol call cannot replace
an assertion about the real client's behavior. Inaccessible client automation
is BLOCKED, with no manual fallback or substituted PASS.

Start with K05's deliberately failing tiny application. Each useful-work assertion
needs an actual code change and independent test; recovery needs a distinguishable
second change. Use a single fsynced increment canary for uncertain turns: one
effect, no automatic resubmission and the existing uncertainty outcome.

Read generations through `spacesuit list --project <id> --format json`, with the
explicit WP-026 `--runtime-profile FILE` selection. Kubernetes uses the closed
`spacesuit.list/v3`; Docker retains v2. The logical fields remain
`projects[].environments[].environment.environmentGeneration` and
`appServerProcessGeneration`. Read physical Pod/container/PVC identities through
authenticated exact API reads after all three namespace UID checks. Verify one
app-server with the protected non-root `PrimaryProcessObservation` and real
session handshake bound to the same container/boot. A name search, Ready flag,
generation or incomplete process inventory is insufficient.

All command capture has a 4 MiB combined bound applied during reading, deadlines,
cancellation and stream cleanup. Retain only redacted assertion metadata. Each
fault uses a known-positive control and is restored before the next. PASS means
every required assertion/cell passed; missing proof is BLOCKED, contradiction is
FAIL and untouched cases are NOT_RUN. `acceptance.py run` supplies five partial
command subchecks and cannot emit whole-case or G12 PASS. T002-T007 supply the
remaining automatic actions before T008 qualification.

## Node faults on k3d

K21 first isolates the selected agent's control path while retaining the old
writer and an independent execution witness. Expect `K8S_FENCING_REQUIRED` and
zero replacement writer. Then `k3d node stop <owned-node-name>` stops that exact
outer container. Independently inspect its complete nested process/cgroup tree
through the local engine; container status, Node NotReady, deletion, a taint or
a timeout alone cannot prove stopped execution. Complete the selected CSI's
fencing procedure and preserve the old node stopped during reattachment.

After those checks, the administrator runs
`k taint nodes <exact-node-name> node.kubernetes.io/out-of-service=spacesuit:NoExecute`
using acceptance.md's helper pinned to the private fixture context. Kubernetes completes old-Pod deletion and
storage detach; the Controller observes the ordinary replacement and admits its
fresh boot. There is no Spacesuit fencing-attestation command or new credential.
The automation must reject a different node/container identity before applying
the taint. A taint alone does not establish physical fencing; the administrator
is trusted to perform the positive checks first. Prove one writer and useful
same-thread continuation. Rejoin the old node only with stale execution closed,
then remove its exact out-of-service taint and require fresh admission.

This qualifies containerized-node refusal/fenced recovery. It does not prove
physical power fencing, array failure, host loss or production high availability.
Unavailable nested-process or storage-fencing proof remains BLOCKED.

## Coverage and completion

Run K01-K35 automatically. K04 is the complete unedited-init case; K15 baseline
isolation; K33-K34 restricted admission/traffic; K35 drift, component loss, restart
and cleanup in both modes. K06 includes real offline-native Slack Fresh and
authentication; K08-K10 all official clients; K18 failed private clone cleanup;
K13/K19 actual outages and no replay; K23/K24 updates with same-thread continuation.

K31 runs `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`,
the owning packages' installed journeys and the common backend conformance runner.
T002 freezes that runner's implemented command; do not invent an executed command.
All results use one candidate revision. G12 is the owner's release decision after
the complete evidence, with every missing prerequisite and defect still visible.
