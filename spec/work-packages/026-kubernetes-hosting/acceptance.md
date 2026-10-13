# WP-026 acceptance

These are required assertions for the implementation. Each backend-kubernetes
testcase lists the cases it requires. All cases below run automatically on the local
k3d cell described below, including the real-client actions. A missing required
observable or automation path is BLOCKED; a contradictory result is FAIL. PASS
requires every assertion in a cell.

## Fixture and evidence rules

Freeze the candidate commit, immutable image digests, actual Codex/client versions,
Kubernetes 1.36 patch, k3d/K3s/runtime/kernel versions, address facts and storage.
The reference cell uses Linux amd64 workers and Windows native clients. Each
additional advertised platform needs its own complete cell.

Current qualification uses private, unsigned candidates. Public image distribution
and image/release signatures are deferred to later public-release preparation.
Use the shared setup sequence with prepared private pins for installation checks;
the anonymous-registry CLI journey is qualified when public candidates exist.
All other installed behavior, data-preservation and cleanup assertions remain
required. Record this evidence scope without claiming public or signed delivery.

Use two synthetic projects, at most three environments and small files on one
disposable local k3d cluster with one server/two workers. K28 adds one temporary
single-server target. Setup creates the namespaces and saves their identities.
Keep an exact private inventory and foreign canaries. Faults and cleanup check
UIDs before effects; never delete by labels alone. No fixture contains user work.
Place system components on the server and use both workers for recovery. Review
total CPU, memory and disk against the manifest limits before creation. No
registry, telemetry stack or evidence store is required.

Storage is K3s' bundled local-path provisioner in shared-filesystem mode over one
volume mounted into every node, through a storage class of the hostPath volume
type. It must show cross-node reattachment, user-namespace access, fsync/locks/
atomic rename/SQLite WAL, deletion with the claim and shared live files. It enforces
no exclusivity at the storage level, so single-writer assertions rest on StatefulSet
identity and the Controller. Storage infrastructure stays outside Controller
authority and no larger storage stack is authorized. Disable CNI NetworkPolicy
enforcement for network cases so the product's own protection is exercised.

Use product commands with saved project/runtime selection. Pin every actual command
and finite test deadline before the run; operation timeout remains pending/uncertain,
never a second operation. Product latency targets are K25's. Read logical identity
through the single spacesuit.list/v3 format and physical identity through its
optional provider observation plus exact authenticated reads. Ready flags alone
do not prove useful work. The supervisor's managed app-server needs a current
child identity check and a real authenticated session handshake bound to its boot.

Primary Codex journeys retain Spacesuit's forced approval/sandbox bypass
(`--yolo`) and prove the container's isolation. Explicitly selected nested Codex
sandbox use is a separate compatibility qualification, not an installation,
launch or primary useful-work prerequisite.

Real-client cases drive the actual clients: VS Code through its own extension test
runner with the Remote SSH extension; the Desktop app through Windows UI Automation;
Slack through the owner's signed-in Chrome session in the selected test workspace;
the phone through the supported official iOS client on a physical iPhone. The
Desktop app and iPhone must be signed in. The physical iPhone's automatic interaction
path remains unqualified and must be established before its cases can pass; missing
device access or automation leaves those cases BLOCKED. Slack browser qualification
does not require a separate user API token. Headless execution cannot establish a GUI or managed
app-server journey; a mock, bot echo, wrapper ID or direct protocol substitute
does not satisfy a real-client assertion. The implementation supplies the automatic
client actions and exact commands before T008. No partial subcheck can emit a
complete-case or G12 PASS.

Each useful-work claim requires a real changed file and independently executed
test. Each continuation claim compares the actual upstream thread and a second
distinguishable edit. Keep exact commands, concise outcomes, versions, identity
comparisons and bounded timings. Keep secrets, private paths, content, raw
transcripts and bulk evidence out of reports. Bound captured output to 4 MiB
during reading, with cancellation and stream cleanup. Restore each fault and
remove only its owned fixture resources before the next independent case.

<a id="k01"></a>

## K01 — Set up the cluster automatically

Run `spacesuit runtime add` against the bounded local k3d fixture. It creates
and binds three private namespaces, discovers address facts, prepares suitable
storage, the shared source claim and node settings, installs the engine and unconditional sandbox profile,
creates certificates and starts the Controller and provisioned Hub. Inspect the
generated closed deployment and exact object identities. No manifest editing,
namespace entry, certificate handling or node command is a user prerequisite.
The one setup packet check must pass; missing prerequisites produce exact failures.
Add an eligible node: its engine/profile arrive automatically and a waiting
environment proceeds without intervention. Compare the unconditional profile's
effective syscall policy with Docker's common definition.

<a id="k02"></a>

## K02 — Reject an invalid target or prerequisite

Exercise wrong runtime/context and same-name replacement of each namespace,
including replacement between identity read and mutation. Test denied reads,
unavailable API, incompatible storage/image/node policy and foreign name collisions.
Attempt setup under a second runtime name in the same cluster, including concurrent
initial setup. Exactly one Spacesuit installation identity may be established;
the rejected attempt does not change the winning installation.
Fail before credentials or project execution; never adopt foreign objects. Reconcile
uncertain effects by original identity. Read-only status/doctor performs no repair,
active packet check or credential capture. Retain already-admitted work on a
read outage under its installed rules; refuse new admission.

<a id="k03"></a>

## K03 — Repeat setup and control the optional Hub

Repeat setup and compare state, ownership and object UIDs. Reconcile only owned
resources. With Radio absent, create no Hub resources; when provisioned, stop/start
the Hub independently, retaining its store. Keep the Controller and its listener
available without restart. Existing environments continue useful work. Enabling
Radio supplies its declared image, claim, private credentials and automatic TLS.

<a id="k04"></a>

## K04 — Register and use a default environment

Use a project file naming its runtime and a published available image. Register
with machine-local connection details and confirm that no environment is created.
An unavailable image fails before effects and names that image. Nothing is built in
the cluster. Launch and use exec, codex, status, stop and remove through saved selection,
without a runtime flag. A default Docker grant is ineffective and reported as
unavailable. A real task through `spacesuit codex` edits and tests the fixture
with its existing forced bypass inside Spacesuit's container.
Inside the user-namespace Pod, passwordless sudo installs a small package and
ordinary administration succeeds; neither runtime user nor sudo can change the
governing network rules. K07/K11/K21 prove package and filesystem persistence.

<a id="k05"></a>

## K05 — Reuse the launch and perform useful work

Use a tiny Python repository with total.py returning an incorrect sum and an
independent unittest that fails. Through the official Codex client, request a fix;
inspect the actual file and run unittest independently. Launch again and compare
environment, app-server and upstream thread identity: no duplicate process or
environment. Managed app-server continuation makes a distinguishable second edit.
Test argv/stdin/stdout/stderr, exit status, TTY resize, cancellation and binary
transport. A replaced target cannot receive a stale exec or attachment.

<a id="k06"></a>

## K06 — Preserve Fresh occupancy replay and concurrency

Run native and real Slack Fresh while native clients are offline. Prove selected
authentication, setup, useful edit/test and one completion. Repeat the same request,
lose its response and race two Fresh requests for one name: one resource/claim and
one logical effect, with an explicit conflict for a distinct occupied request.
An occupied name never mutates existing work. Pending and uncertain creations keep
quota reservations. Invalid or stale authority cannot create an environment.

<a id="k07"></a>

## K07 — Retain the filesystem and task through stop and start

Install a package with sudo and fsync separate markers under /usr, /etc, home
and /workspace. Stop the environment, restart the Controller and wait beyond an
ordinary idle interval; the StatefulSet remains at zero and its disk remains.
Start through saved selection: all markers and the package survive, the new boot
starts closed and the same upstream thread continues with a second useful edit.
Repeat for strong home/workspace data and separately retained volume scopes.
Verify there is no elapsed-time deletion of environment storage. Creating a new
top-level directory fails as read-only and `/tmp` does not persist; both are
stated limits.

<a id="k08"></a>

## K08 — Continue from Slack with client A offline

Disconnect client A and all of its background processes. Through real Slack,
continue the same task, inspect changed code and run the test independently.
Exercise steer, interrupt, reconnect, attachments and duplicate delivery. Preserve
actual upstream thread identity and one app-server. Stop/start the Hub and resume
through it without losing environment work or depending on a native bridge.

<a id="k09"></a>

## K09 — Continue the same thread from client B and phone

Use actual Desktop/native clients on client B and the actual paired phone Remote
client. With client A offline, find the same upstream task and perform a distinct
edit/test from each required client. Exercise reconnect and interruption without
creating another environment, replaying an uncertain turn or sharing a different
environment's history. A protocol substitute cannot prove the client journey.

<a id="k10"></a>

## K10 — Edit and test through VS Code SSH

Open the existing environment through real VS Code Remote SSH and the private
SSH proxy. Edit /workspace and run its test; reconnect without a second environment.
Test wrong/replaced host keys, stale environment generation, unauthorized user and
arbitrary forwarding. Preserve pinned host identity and restrict transport to the
exact current primary/port. No public listener or resident workstation bridge.

<a id="k11"></a>

## K11 — Replace the primary Pod and preserve installed tools

Create K07's package and four fsynced markers, then delete only the exact primary
Pod using its UID. Observe a new closed Pod on the same environment disk, automatic
rule installation/read-back and one app-server. The package runs, all markers
survive and the actual prior thread makes a second useful edit. Repeat in strong
mode with writable home/workspace. Test failed filesystem preparation and full
storage: no project code, sshd or Codex starts. Replace service-start files on the
persistent filesystem with sudo; the next boot still starts closed. Explicitly
replace the base image while the environment is offline. Verify the same
StatefulSet and environment-claim UIDs, new image-derived files, preserved workspace
and Codex state, and exact retained volume claims. Interrupt filesystem replacement
and lose the completion reply; the environment stays closed, preserved data remains
recoverable, and replay completes the original operation without replacing its
disk or discarding acknowledged state.

<a id="k12"></a>

## K12 — Recover Hub and Controller independently

On both Docker and Kubernetes, restart the Controller and lose engine/inspector
observation independently while a real agent edits and tests. Through each required
reachable control route, exchange chat, steer, interrupt and disconnect/reconnect
with existing credentials to the exact admitted boot. Verify useful resumed work,
unchanged boot/thread identity and no extra authority. Race new boots, new credential
delivery and plan changes; all remain blocked. Try a stale capability against a
replacement/unknown boot; refuse it. Keep allowed and forbidden traffic running.

Restart the Hub separately: Radio is unavailable while it is down, other reachable
clients continue. Restore routes automatically without restarting the agent, adding
resources, duplicating writers or replaying uncertain turns. Recovered observation
reads the exact current rules before returning to healthy. Explicitly stopped
environments remain stopped. Service or transport loss is recorded separately from
protection drift; no test claims communication through a transport that is down.

<a id="k13"></a>

## K13 — Recover lost replies without replaying uncertain work

Interrupt API replies before/after create, delete, exec, upload and turn completion.
Reconcile lifecycle effects by their original operation/UID rather than retrying
under a new identity. Use one fsynced increment canary to prove a turn runs once.
Unknown task completion remains explicit; no automatic task, exec or upload replay.
Native history and a distinguishable next edit prove continuation without claiming
that an interrupted live turn migrated transparently.

<a id="k14"></a>

## K14 — Separate credentials and API authority

Use synthetic secrets and authenticated API requests. Environment, policy, helper,
Hub and engine have no hosting API token. The Controller can read exactly the
three named Namespace objects, manipulate declared workload objects and reach the
engine through scoped exec. It can renew only the two fixed control TLS Secrets.
When Radio is enabled it can GET only system `pods/hub-0` and
`apps/statefulsets/hub` for the current Hub ingress binding. Deny other system
Pod/StatefulSet names, list/watch, mutation, exec and forwarding. No Hub reads
are granted without Radio. Reject a foreign owner UID or stopped/unready Hub
before using its addresses for new ingress.
Deny unrelated namespaces/Secrets, namespace enumeration/mutation, node access,
RBAC/token creation, impersonation and system Pod create/exec. Check actual mounts,
credentials and denied effects as well as generated roles. Preserve foreign canaries.

<a id="k15"></a>

## K15 — Enforce baseline network and peer isolation

With CNI NetworkPolicy enforcement disabled, run positive-control traffic and
denied traffic from the runtime user, default sudo, project hooks, Codex/app-server
tools with forced bypass and owner exec. Deny other environments, system/engine addresses,
hosting API, nodes, metadata and undeclared ingress through routed, bridged and
Service paths. Real Hub SSH succeeds; API forwarding alone is insufficient.
Both modes install/read back/compare the program before opening. Launch creates
no responder or probe Pod and sends no packet probes. Neither agent identity can
alter/bypass rules; denied IPv6 has an actual reachable positive control.

<a id="k16"></a>

## K16 — Honor automatic copy live and authentication bindings

Register declared copy/live file and directory inputs, RO/RW access and selected
authentication. The product derives exact source bindings without a mapping file.
Test disabled sources, missing/unsafe paths, traversal, symlinks, wrong type and
target conflicts. RO denies writes; selected RW files support actual upstream
refresh. Two environments share the selected authentication file and continue real
work while homes, histories, workspace and unselected siblings stay private.
Change a live cluster source while the host is offline; reconnect never uploads
stale host bytes. Explicit host refresh updates that same file in place and both
mounts see it. Interrupt helper transfer/publication; preserve uncertainty, never
replay blindly and remove only its exact UID. Include a private Git clone and
concurrent authentication renewal with private credentials.

<a id="k17"></a>

## K17 — Reject incompatible requests with an exact reason

At registration, exercise every strong restriction in the package table: requested
root/capabilities/escalation, engine access, incompatible destinations/protocols,
dynamic grants and incompatible update or connection behavior. Apply one rejection
rule with the precise incompatibility before effects. Default Docker grants remain
accepted but ineffective/reported. Unknown fields, malformed identity, unsafe source
authority and unqualified runtime/storage fail closed; no weaker profile is selected.
Logical IDs/session names retain the shared accepted grammar.

<a id="k18"></a>

## K18 — Clean partial failures by original ownership

Inject pull, claim/provisioning, scheduling, filesystem preparation, network,
shared setup and private clone failures at successive creation boundaries. Report
the exact phase; never claim Ready. Retain the journal's original creation identity
and reconcile missing replies. Authorized cleanup removes only selected owned
resources and environment-lifetime storage, preserves retained scopes and foreign
objects, and releases quota only when absence is confirmed. Forbidden/timeout is
unknown, never absent. No orphan helper or unprotected executable Pod remains.

<a id="k19"></a>

## K19 — Survive API and provider outages

Interrupt hosting API, Slack, model and package endpoints independently. Existing
work follows its dependency semantics without restart storms or blind replay.
Restore each path and resume the same task. Expired watches relist with bounded
memory; projected credentials refresh; cancellation closes streams/threads.
Read outages do not become resource absence or successful cleanup. An unavailable
update service cannot break the current verified runtime.

<a id="k20"></a>

## K20 — Enforce quotas resources and full storage

Set total/running quotas to two/one and race requests, including partial/uncertain
creations. Prove atomic reservations and exact release. Exercise CPU/memory bounds,
OOM and full environment/Controller/Hub storage. Failed durable writes cannot be
acknowledged as committed. Expose the bounded reason, preserve prior durable state
and keep unsafe boots closed. Measure bounded queue/output/scratch behavior.

<a id="k21"></a>

## K21 — Recover node death automatically and block partitions

First partition one fixture worker's control path while an independent witness
shows the old writer still running. Refuse a successor and expose uncertainty.
Then stop that exact owned worker and remove its node object, as a cloud provider
does when a machine is gone, so that Kubernetes releases the old Pod. Without a human step,
the Controller observes those facts and resumes on the other worker with the same
disk and thread, K07's package/markers, fresh closed boot and read-back admission.
Spacesuit never declares death or force-deletes. Prove one writer throughout and
close stale execution before rejoining the old worker. The fixture records how the
cluster established safe release and proves it with independent observations.
If k3d/storage cannot provide this automatic path, the case is BLOCKED; a manual
taint cannot substitute.

<a id="k22"></a>

## K22 — Renew and revoke private credentials automatically

Drive certificate expiry/renewal through the product's automatic path. New coherent
material becomes active without editing Secrets or restarting services by hand.
Reject absent, untrusted, wrong-name, wrong-usage, expired and not-yet-valid peers
before dispatch in both Hub-to-Controller and Controller-to-Hub directions.
Prove the Hub endpoint's closed lifecycle subset and rejection of owner-only
administration with an otherwise valid Controller identity. Exercise revocation:
old credentials fail at both endpoints and existing old connections close before
success; renewal proves new authenticated requests in both directions. Interrupted
rotation stays closed where uncertain. Verify token/authentication refresh and
private redaction without exposing real values; running work remains protected.

<a id="k23"></a>

## K23 — Activate Codex updates with preserved tools and task

Install a tool with sudo and start a real default task. While busy or activity is
unknown, stage the verified update once and defer activation. At observed idle,
stop Codex, switch to the durable staged version and restart it inside the same
Pod. Verify unchanged Pod UID, usable installed tool, workspace and upstream thread,
then perform a second useful edit. Default agent writes to Codex files are allowed.
Unrelated operating-system processes do not prevent checking the managed
app-server's identity or its thread/background-command activity.
Exercise invalid package, lost reply and recoverable activation failure. Strong
running work reports deferred. At the next start the closed supervisor verifies the
staged package against the Controller's digest and switches before opening, as UID
1000 with no capabilities; a modified package is refused and the previous version stays.

<a id="k24"></a>

## K24 — Upgrade and roll back compatible system state

Upgrade immutable Controller/Hub artifacts with a supported state version; healthy
environments and their disks stay intact. Verify same-thread useful continuation.
Rollback only when retained state is compatible; otherwise refuse and preserve the
retained state. No automatic project-image rollout, duplicate RuntimeId writer
or silent downgrade occurs. New image recreation follows explicit selection and
the accepted environment/volume lifetime rules.

<a id="k25"></a>

## K25 — Measure launch latency and resource budgets

Measure the shared launch on Docker first. For Kubernetes, measure bare Pod start
with the same image/storage and no product logic. Take 20 measured samples after
one unmeasured warm-up for each series: warm existing-environment start, Codex-client
attachment through `spacesuit launch --connect`, SSH-shell attachment through the
supported Spacesuit SSH path, and status. Both attachment series target an already
running, ready environment. Record each series' exact command and readiness/completion
boundary and report its p50/p95/max separately.

Report against non-blocking p95 targets of start 15 s, Codex-client attachment 6 s,
SSH-shell attachment 6 s, and status 1 s, with each attachment target assessed
independently. Report every launch against the 2–3 s goal as well. A latency target
miss alone does not fail K25; required measurement, automation and useful-work
evidence remain acceptance conditions. Report first pull, first provisioning and
storage attach separately. Time each necessary start step, overlap, policy preparation
and filesystem work; state each wait's reliability reason. Verify event-based readiness
and no per-start runtime recopy/reverification. Measure ten-minute idle and active
product resources separately from the cluster/storage fixture; the existing CPU/RSS
bounds remain required.

<a id="k27"></a>

## K27 — Completely uninstall or explicitly retain installation state

Run `spacesuit remove runtime NAME` through its exact preview and confirmation.
Include all installation-owned environments and persistent data. Verify the full
cleanup set and ordering in hosting design section 11: no active compute/writers,
owned API resources, unreclaimed volumes, generated storage entry or owned node
profile/settings remain when success is reported. Keep foreign canaries, external
source originals and the underlying cluster unchanged. Interrupt removal and retry;
reconcile original ownership without deleting replacement objects or claiming
completion while cleanup is pending.

Separately remove with `--retain-state` and reinstall. Stop all compute and preserve
exact Controller, Hub, environment and selected source bindings; never delete an
environment StatefulSet as part of retained maintenance. The preview identifies
what is retained. Reconcile ownership and enforce one writer before service startup.

<a id="k28"></a>

## K28 — Preserve selected external Kubernetes access

Use one separate bounded target cluster with a synthetic ConfigMap namespace.
Project-selected credentials permit only that declared external scope. Real Codex
work reads/changes the allowed object and verifies it; unrelated external objects
and hosting API/credentials remain inaccessible. Read-only selection refuses writes.
Never reuse hosting authority as project authority; remove only owned fixtures.

<a id="k29"></a>

## K29 — Preserve optional collaboration authorization

Collaboration is off by default. Exercise denied child/session access and unchanged
ordinary behavior. If advertised, require G11 and real authorized cross-session
useful work under existing permissions, routing, state and cleanup rules. Unauthorized
peers cannot gain filesystem, network, runtime or session authority. Optional feature
absence cannot skip the required default-off denial assertions.

<a id="k30"></a>

## K30 — Remove only exact owned resources and environment storage

Preview selected resources, confirm ordinary removal and inspect exact identities.
Only environment removal deletes its StatefulSet; Kubernetes claim ownership with
whenDeleted=Delete and whenScaled=Retain deletes its disk without a timer and the
storage reclaim policy deletes underlying data. Separately retained volume scopes
and unselected source claims remain. Pod deletion/stop never deletes that disk.
Reject changed UID/resourceVersion, stale session/generation and foreign collisions.
Remove protection only after confirmed quiescence; missing proof remains pending.
Check all canaries, helpers, streams, quota reservations and selected resource absence.

<a id="k31"></a>

## K31 — Prove shared implementation and Docker behavior

Run the common real-backend lifecycle/configuration conformance suite for Docker
and Kubernetes, including registration, Fresh, setup, replay, retention, recreation,
updates and exact cleanup. Review source ownership: one shared service, preparation,
setup, compiler/inspector, resolver and gateway. Provider effects stay behind neutral
types. T002 removes launch probes and adds the ordinary TLS-name barrier once in
shared code; qualify ADR-013 continuation on both backends with real chat, steer,
interrupt and authenticated same-boot reconnect during observation loss. Exercise
blocked new authority, unavailable transport recovery and observed drift cutoff.
Keep Docker strong remote launch/restart limitations explicit.
Run cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings,
cargo test --workspace and the affected installed journeys. Use the actual implemented
conformance command; no passing result is inferred from schema validation.

<a id="k32"></a>

## K32 — Qualify candidate artifacts and freeze support claims

Verify immutable image identities, SBOMs/licenses, dependency/MSRV bounds,
installation instructions and clean secret/public-content scans. Public image
delivery and image/release signatures are deferred to public-release preparation.
Run trusted full specification validation at the candidate head.
Execute every case in this document automatically
in the frozen cell and report every assertion. G12 may cover only fully passing
cells, independently of G9; missing prerequisites/automation are visible BLOCKED
results. Do not claim physical power/storage-array or production-HA qualification
from containerized workers.

<a id="k33"></a>

## K33 — Admit strong work from current read-back

Register a compatible strong project. Trace environment and policy-Pod creation,
delivery of the environment address to the policy services, primary startup, both
program installations/read-backs and one boot-bound open call. The policy Pod is
created together with the environment Pod and overlaps container/rule work; its
listeners open only after it has the environment's address and its baseline;
opening waits for matching rules and ready protected policy services. No launch
probe runs. Test wrong/stale digests, new engine incarnation and changed Pod/container
identity: remain closed. Every new boot starts closed. Prove non-root/zero-capability/
no-escalation authority, Codex work with forced bypass, real edit/test and offline-native Slack Fresh.

<a id="k34"></a>

## K34 — Prove allowed servers ports and protocols

Use reachable positive controls and actual packets for runtime user, hooks,
Codex/app-server tools with forced bypass and owner exec. Connections reach only servers
behind allowed names/addresses on declared ports/protocols; everything else,
including non-loopback IPv6, is denied. The guarantee does not decide which site
an agent uses on a shared server. A DNS answer is never itself a direct grant.
Test policy-only DNS, exact IP/CIDR routes, normalized names, CNAME/rebinding and
protected node/cluster/metadata answers from both environment and policy Pod.
For ordinary hostname routes, allowed initial TLS name works and a different
stated name closes; plain TCP, server-first and UDP work without greeting waits.
Managed Codex routes still require TLS and exact name. Verify encryption stays
end to end. Grants cannot change while running; stop and fresh start applies a change.

<a id="k35"></a>

## K35 — Verify drift loss exact binding and bounded cleanup

Apply/inspect/remove one environment and one exact namespace per request. Other
environments keep their rules. Test environment and policy targets, all stale
identities, unknown input, the 1 MiB/256-route bounds, queue saturation and lost
replies; no truncation or unbounded work. Remove requires positive quiescence.
In both modes, alter installed rules through trusted fixture authority: detection
installs/read-backs drop-all and normally stops the workload. Hold an allowed stream
open and trigger new server bytes: drop-all cuts it too. Unknown containment is
a visible failure; measure exposure without claiming immunity to the trusted owner.
Lose Controller/API/engine observation: installed protection and admitted work
continue with real chat, steer, interrupt and authenticated reconnect to the same
boot; new boots, credentials and authority changes are refused on both backends.
Prove a replaced/unknown boot cannot inherit a historical admission or capability.
Lose/replace policy services: no direct or alternate hostname path opens. Recover
through exact current observation; restarted boots begin closed. Cleanup proves
quiescence before removing scaffolding and leaves other environments/foreign canaries intact.
