# WP-026 automatic local qualification

The owner's 2026-10-07 correction selects **local k3d only and automatic
execution for every test**. This replaces the Q8 proposal for separate local
and VM environments and an automated/human split. The numbered procedures in
[acceptance.md](acceptance.md) are assertions for automation, including their
real-client and administration actions. There is no manual acceptance tier.
This is the test contract for the future implementation, not a record of live
tests having run.

## Local clusters and bounded fixtures

Use one disposable k3d cluster at a time, with one K3s server and two agent
containers on the local Docker-compatible engine. Use k3d 5.9.0 and pin the
K3s patch/image digest separately for each required Kubernetes minor. Recreate
the same fixture sequentially for 1.35/1.36 and the existing architecture
matrix; do not allocate VMs or a second full hosting reference cluster. Missing local
architecture or client automation is BLOCKED for that cell.

K28 alone additionally needs a separate external API target. For that case,
create one temporary single-server k3d cluster on the same local engine, with
no Spacesuit installation, storage add-ons or worker nodes. Grant only its
synthetic ConfigMap namespace and remove this exact target after K28. Include
this one-container increment in the preflight resource budget; a second
namespace on the hosting cluster cannot prove external-cluster separation.

Use K3s's bundled Flannel VXLAN, kube-proxy and kube-router NetworkPolicy
controller first. Pin their actual versions with the K3s release. Qualify
their real packet paths against both guards, including bridged traffic and
Service translation. Neither a plugin name nor an accepted policy object is
proof. Do not add a different CNI as an unreviewed fallback. The upstream
[network options](https://docs.k3s.io/installation/network-options/) and
[network services](https://docs.k3s.io/networking/networking-services) describe
this baseline; they do not establish Spacesuit containment.

Place Hub, Controller, policy Pods and test storage on the server node. Label
and taint both agent nodes for strong environments; run the node guard on
both. Default-allow fixtures can use the server. The node guard's dedicated
namespace is the only extra product namespace for strong mode. Upstream CSI
and the tiny test storage server use a separate QA infrastructure namespace,
outside Controller authority. Two projects, at most three environments and
small synthetic files are sufficient. Do not add a registry, telemetry stack,
test service or evidence store.

Use the upstream NFS CSI driver and its
[test-server procedure](https://github.com/kubernetes-csi/csi-driver-nfs/tree/master/deploy/example/nfs-provisioner)
for shared storage, with the export retained in a task-owned local engine
volume on the server node. Pin actual driver/sidecar/server image digests,
including architecture availability, before running. Qualify RWOP for private
claims, RWX for explicitly shared input claims, read-only mounts, fsync,
rename, locking and the selected real authentication write-back behavior.
The driver/example is a local fixture, not a production-storage endorsement.
An unavailable server image, kernel feature, access mode or file semantic is
BLOCKED; local-path storage cannot silently substitute for cross-node tests.

Before fixture creation, record available local CPU/RAM/disk and the sum of
the bounded manifest requests/limits. Refuse a footprint that exceeds the
selected local engine allocation. K25 measures product costs independently
of K3s/CSI overhead. Inventory exact engine container/volume and Kubernetes
UIDs, retain only that small inventory privately, and clean up only those
owned identities after the test. No test data archive is retained.

## Automatic execution and proof

| Surface | Automatic action | Required observable |
|---|---|---|
| Provider, lifecycle, storage, security and operations | Existing CLI/API commands, shared conformance harness and bounded fault injection | Exact typed outcome, authoritative identities, external file/test result and exact cleanup |
| Official Codex CLI | Run `spacesuit codex` with a deterministic edit request, then its supported resume path | Actual changed file, independent `python3 -m unittest -q`, upstream thread identity and retained state |
| Managed app-server/session | Reuse the existing real session driver and its `thread/read` / `thread/resume` path | Original managed thread, useful second edit and no duplicate app-server or turn |
| Desktop, VS Code, Slack and phone | Agent-controlled actions through the real installed/authenticated client or its supported UI automation | The same visible task/file, an actual follow-up edit/test and client-specific reconnect/interrupt behavior |
| Administration | Script the published install, renewal, quiescence, backup, restore and removal procedures with explicit QA identities | Correct retained claims/credentials, failed old authority after revocation and unchanged foreign canaries |

Headless `spacesuit codex` currently uses `codex exec`; it does not prove the
managed app-server or official GUI paths. Pin the upstream resume/event format
to the selected Codex release. A wrapper run ID is not a Codex thread ID.
Automating a real client does not permit replacing it with a mock, a bot echo
or a direct protocol call for an assertion about that client's behavior.
When a required authenticated client cannot be operated automatically, record
BLOCKED and its missing capability; do not invent a manual fallback or PASS.

The fixture starts with `total.py` returning zero and the three deterministic
tests in K05. Every useful-work assertion requires an actual code change and
an independently executed test, followed by a second distinguishable change
after recovery where specified. For an uncertain turn, use a single fsynced
increment canary: exactly one effect, no automatic resubmission, and the
existing uncertainty outcome. Match both headless and managed-thread paths to
their respective assertions.

Read generations through the existing `spacesuit list --project <id>
--format json` report (`spacesuit.list/v2`), under
`projects[].environments[].environment.environmentGeneration` and
`appServerProcessGeneration`; the Kubernetes runtime selector is added by
WP-026. Obtain Pod UID, container ID and PVC UID from authenticated exact API
reads after namespace UID checks. Exactly one app-server additionally requires
Q2's trusted process inspection bound to that same container/boot, plus a real
session handshake. A generation, Pod readiness or process-name search alone
cannot prove it.

Use the protected helper's `inspect-primary` result and
`PrimaryProcessObservation` contract: complete enumeration, one exact
PID/start-time/runtime-artifact tuple, and matching Pod/container/admission
nonce. An incomplete or overflowed observation is BLOCKED for that assertion.

All command capture has a 4 MiB combined byte bound applied while reading,
explicit deadlines, cancellation and stream cleanup. Retain metadata-only
assertion results. Faults use a reachable positive control and restore the
changed object/path before the next case. Every case has one verdict over all
its required assertions and cells: FAIL on contradiction; BLOCKED on missing
proof/prerequisite; NOT_RUN until attempted; PASS only when all pass.
`acceptance.py run` currently supplies five partial command subchecks. It
cannot emit a whole-case or G12 pass. T002-T006 must supply the remaining
automatic actions before qualification.

## Node faults on k3d

K21 first partitions an agent's control path while retaining its old writer
and an independent execution witness. Assert `K8S_FENCING_REQUIRED` and zero
replacement writer. Then stop that exact outer k3d node container using
`k3d node stop <owned-node-name>` and independently verify, through the local
engine, that its entire nested process/cgroup tree has stopped. Container
status, Node NotReady, Pod deletion, an out-of-service taint or a timeout alone
is insufficient. Keep the old container stopped while the original claims
are mounted on the other agent, and prove exactly one writer and useful
same-thread continuation. Restart the old node only with its stale primary
closed and fresh admission required.

This tests the product's refusal and fenced replacement on containerized
nodes. It does not qualify physical power fencing, a storage-array failure,
host loss or production high availability. These limits do not remove the
at-most-one-writer requirement. If the engine cannot prove nested execution
stopped, the recovery assertion is BLOCKED.

## Coverage and completion

Run every catalog case K01-K38 automatically. K33-K38 expand strong-mode
qualification; K15 remains the baseline isolation and common routing case.
The required assertions include offline Slack Fresh and real authentication
(K06), independent Hub stop/start (K03/K12), retained Git/SSH/pairing (K07),
all official clients (K08-K10), failed private clone cleanup (K18), actual
provider outage and no replay (K13/K19), and upgrades with real same-thread
continuation (K23/K24). No assertion is satisfied by adding its catalog row.

K31 runs the existing workspace commands `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace`, plus the owning packages' installed journeys and
common backend conformance runner. Freeze the new runner's exact implemented
command in T002; never present an invented executable as having run. Use the
same candidate revision for all results. G12 remains the owner's release
decision after the complete automatic evidence; no further per-design Q8/Q9
approval round is required to finish this specification amendment.
