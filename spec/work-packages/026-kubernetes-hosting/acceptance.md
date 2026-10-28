# WP-026 acceptance

These cases define complete qualification claims. Each backend-kubernetes
testcase lists the cases it requires. Qualification runs automatically on the local
k3d cell except the owner-manual observations in the qualification rules. Missing
required observations, required automation or owner-manual evidence is BLOCKED;
a contradictory result is FAIL. PASS requires every assertion in a cell.

## Ordinary development and profiling

Aim for about five minutes (300 seconds) for a whole same-change feedback batch,
including test compilation, setup, sampling, collection and cleanup. This is a
planning target, not a timeout or pass/fail gate. Choose proportionate checks of
changed contracts and behavior that resolve concrete questions and advance delivery.
Longer necessary checks need a concrete risk or decision to justify them, not a
new approval solely for exceeding the target. Count total elapsed time across
commands and retries; exceeding the target alone causes neither failure nor an
automatic retry. Report incomplete evidence plainly and keep feature work moving.

Reuse verified task-owned prepared fixtures where possible, preserving current
ownership, identity and cleanup guarantees. A timing observation does not require
reinstallation, a model edit, a security tour or a resource-endurance window.
Take minimal representative before/after observations of affected paths where
useful. Report actual sample counts, commands, completion boundaries,
individual timings for small samples, and missing or partial evidence explicitly.
There is no mandatory sample or warm-up count for an implementation gate.

Profiling is optional diagnostic evidence. Shared live request totals are observed
values, never expected-count equality assertions, pass/fail conditions or waiting
barriers. Exact request-count assertions belong only in deterministic tests that
control every sender. Incomplete capture, count mismatches or malformed metadata
make the affected metrics partial or unavailable. They cannot support a metric or
coverage claim, and cannot by themselves fail a product-behavior verdict or block
implementation. Actual failures of ownership, security, identity or operation
completion remain failures.

Full tooling self-tests, complete qualification/security matrices and resource
endurance are separate campaigns requiring an explicit request under this rule;
an earlier broad goal or campaign instruction does not authorize another run.
They are not prerequisites to each development iteration or profiling repair.
This bounded path does not complete K25, a qualification case or G12, or waive any
required full-campaign or owner-manual evidence. Unperformed qualification stays
explicitly unproven.

## Fixture and evidence rules

The WP-026 qualification harness and evidence are retained locally and excluded
from product commits at the owner's direction. Product source, ordinary focused
regression tests and canonical test intent remain versioned. This storage rule
does not waive an assertion or establish a case, task or G12 PASS.

Owner exception (2026-10-25): preserve the recovered harness sources and their
test-only compile wiring on `feature/wp026-mac-validation-harness`, separately
from `main`, for the remaining Mac validation. Keep credentials, live state,
detailed receipts and build artifacts local. Source transfer and compilation do
not qualify the Mac cell or change the evidence-reuse requirements below.

Record each run's candidate commit, immutable image digests, actual Codex/client
versions, Kubernetes 1.36 patch, k3d/K3s/runtime/kernel versions, address facts and
storage. New image builds always select the latest official Codex release and
current OS packages under WP-017 T008. Recorded versions identify tested bytes;
they are not a release allowlist or permission to hold Codex at a reviewed
version. Managed updates retain FR-HOST-CONTROL-011-CODEX-UPDATES' asynchronous
discovery and safe activation rules.

Owner exception (2026-10-26): for the remaining Mac K23 verification only, build
one disposable native ARM64 reference base image with official Codex 0.163.0,
then exercise the real transition to 0.164.0. Use the production Dockerfile and
verified official package; retain current OS packages. The selected final
candidate remains on 0.164.0. This exception supplies an older reference, not a
new release allowlist or a changed update policy. Remove the reference image
after verification; keep exact identities and concise outcomes.

ARM64 and AMD64 hosting are both required. The original reference cell used Linux
AMD64 workers and Windows native clients. The owner-directed Mac cell uses native
ARM64 workers in k3d on OrbStack, plus direct OrbStack environments. Record backend
and client architectures independently. Verify every component image, selected
Codex package, installed sandbox profile and scheduled workload matches the
backend's native architecture, including restart, update and exact node cleanup.
Do not substitute an AMD64 cluster or emulation for the ARM64 cell. Both native
cells require complete applicable qualification; Windows observations alone do
not qualify ARM64 hosting or macOS clients. Evidence reuse remains assertion-level
under the rules below, and a historical reference cell is never an architecture
allowlist.

Owner correction (2026-10-26): run the Mac cell with OrbStack's existing lower
memory allocation. The historical 16-GiB fixture is not a qualification minimum.
Freeze and record the actual shared-host resources and node limits (this campaign:
8 GiB total node limits, split 2 GiB server and 3 GiB per agent), and report measured
performance against that configuration. Do not reject a run solely for using less
memory. Required behavior, exact cleanup and product CPU/RSS bounds are unchanged.

For the group-OOM stimulus only, redistribute that same eight-GiB node budget to
2/5/1 GiB so the canonical four-GiB environment can exhaust its own limit before
an ancestor. Keep the one-GiB worker unschedulable for this case, verify actual
headroom before allocation, and restore the exact 2/3/3-GiB limits and scheduling
after public removal. Do not change OrbStack's allocation or the separate retained
K09 cell. Host swap is not a fixture rejection when the exact workload cgroup's
swap maximum and observed swap use are zero; keep the kernel group-OOM and
unchanged ancestor-OOM counter assertions.

Qualify one selected candidate and reference cell. Earlier passing assertions may
be reused when retained evidence and a recorded impact review establish that the
exercised behavior, dependencies, assertions and relevant artifact, client and
cell facts remain applicable. Preserve the original result and identities; do not
describe historical execution as execution on the selected candidate. Execute
every required assertion lacking sufficient applicable evidence or affected by a
relevant change. Preserve failures and qualification limits in the record.

On 2026-10-20 the owner removed the powered-off-machine and offline-originating-client
prerequisite and confirmed separate-device Slack, Codex Remote and Codex Desktop
use. That report supplies the owner verification for separate-device access through
those clients. It does not assert that the agent observed those UI actions or
measured unreported versions, identities or individual scenarios. K06, K08, K09,
K10 and K33 require no additional offline interval or repeated shutdown campaign.
The cluster host remains running. Existing useful-work, identity, independent-test,
interruption/reconnect, security and cleanup assertions remain mandatory; evidence
stays attributed to the observations that actually establish each assertion.
Native, protocol, security, standalone client and K25 checks remain automated.
Manual evidence must identify the frozen candidate, reference cell and actual
client versions. Missing manual results cannot establish a complete-case PASS,
task completion or G12 acceptance. Once T005's automatic assertions and exact
cleanup pass, automatic T006 may proceed while T005's owner-manual results remain
pending. Automatic T007 may then proceed after all T006 automatic assertions and
exact cleanup pass, while only T006's real-client K33 result remains pending.
These execution exceptions do not complete T005 or T006 and waive no acceptance
assertion.

After prerequisite T005/T006 and T007 automatic assertions and exact cleanup are
satisfied, T008's automatic work may proceed while designated owner-manual
procedures and results remain pending. Automatic procedures must be executable
before their execution; manual procedures before their later manual execution.
This exception does not complete T005, T006, full T008, cases containing pending
manual assertions, or G12. All existing manual and behavioral requirements remain
mandatory.

For K15, Slack channel cleanup remains owner-managed. On 2026-10-15
(America/Los_Angeles), the owner directed that repeated channel-cleanup
verification and owner confirmation no longer gate further qualification.
Do not repeat those checks or infer that the channels were deleted. All K15
network, authenticated Hub SSH, exact local/cluster cleanup and public runtime
uninstall checks remain automatic and mandatory.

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

For automated real-client actions, drive VS Code through its own extension test
runner with the Remote SSH extension; the Desktop app through Windows UI Automation;
and Slack through the owner's signed-in Chrome session in the selected test workspace.
The owner performs any required physical-iPhone actions through the supported
official iOS client. Owner verification is recorded under the rule above.
The Desktop app and iPhone must be signed in. Slack browser qualification
does not require a separate user API token. Headless execution cannot establish a GUI or managed
app-server journey; a mock, bot echo, wrapper ID or direct protocol substitute
does not satisfy a real-client assertion. The implementation supplies the required
automatic client actions, owner-manual procedures and exact commands according to
the procedure-readiness rule above.
No partial subcheck can emit a complete-case or G12 PASS.

Each useful-work claim requires a real changed file and independently executed
test. Each continuation claim compares the actual upstream thread and a second
distinguishable edit. Keep exact commands, concise outcomes, versions, identity
comparisons and bounded timings. Keep secrets, private paths, content, raw
transcripts and bulk evidence out of reports. Bound captured output to 4 MiB
during reading, with cancellation and stream cleanup. Restore each fault and
remove only its owned fixture resources before the next independent case.

<a id="k01"></a>

## K01 â€” Set up the cluster automatically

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

## K02 â€” Reject an invalid target or prerequisite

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

## K03 â€” Repeat setup and control the optional Hub

Repeat setup and compare state, ownership and object UIDs. Reconcile only owned
resources. With Radio absent, create no Hub resources; when provisioned, stop/start
the Hub independently, retaining its store. Keep the Controller and its listener
available without restart. Existing environments continue useful work. Enabling
Radio supplies its declared image, claim, private credentials and automatic TLS.

<a id="k04"></a>

## K04 â€” Register and use a default environment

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

## K05 â€” Reuse the launch and perform useful work

Use a tiny Python repository with total.py returning an incorrect sum and an
independent unittest that fails. Through the official Codex client, request a fix;
inspect the actual file and run unittest independently. Launch again and compare
environment, app-server and upstream thread identity: no duplicate process or
environment. Managed app-server continuation makes a distinguishable second edit.
Test argv/stdin/stdout/stderr, exit status, TTY resize, cancellation and binary
transport. A replaced target cannot receive a stale exec or attachment.

For the initial launch, Open admits a boot with no Codex or sshd child. Selected
initial inputs and authentication are published through current-admission API exec
before the first managed start; there is no temporary app-server to stop and
restart. Reuse the focused contract/security cases for ordering, failed publication,
never-started access refusal and retained SSH-key coverage. Later changed
credentials on a running app-server preserve the existing stop, publish and
restart behavior. Useful readiness still requires the actual process and session.

<a id="k06"></a>

## K06 â€” Preserve Fresh occupancy replay and concurrency

Native `spacesuit launch` selects `default` when `--session` is omitted and the
named session when it is supplied. It creates an absent environment and reuses an
existing one. Real Slack Fresh uses the
existing remote create-only operation. Prove selected authentication, setup,
useful edit/test and one completion through each path.

Repeat the original request after losing its response and race requests for one
name: one resource/claim and one logical creation. A distinct occupied Slack Fresh
request returns an explicit conflict; native launch reuses the selected session.
Neither selection nor replay replaces or mutates existing work. Pending and
uncertain creations keep quota reservations. Invalid or stale authority cannot
create an environment.

<a id="k07"></a>

## K07 â€” Retain the filesystem and task through stop and start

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

## K08 â€” Continue the same task from Slack

Through real Slack,
continue the same task, inspect changed code and run the test independently.
Exercise steer, interrupt, reconnect, attachments and duplicate delivery. Preserve
actual upstream thread identity and one app-server. Stop/start the Hub and resume
through it without losing environment work or depending on a native bridge.

<a id="k09"></a>

## K09 â€” Continue the same thread from native clients and phone

Use actual Desktop/native clients and the actual paired phone Remote client.
The owner removed the requirement for a second physical Windows computer on
2026-10-20. Native continuation may use another client process on the selected
workstation, without a local project checkout or a local Docker dependency.
Find the same upstream task and perform a distinct
edit/test from each required client. Exercise reconnect and interruption without
creating another environment, replaying an uncertain turn or sharing a different
environment's history. A protocol substitute cannot prove the client journey.

Owner amendment (2026-10-21): phone Remote interruption is deferred and does not
gate K09. Preserve its observed outcome for later investigation without assuming
an upstream cause. Native/Desktop interruption, each client's useful edit/test,
same-thread reconnect and identity preservation remain required. K08 retains the
actual Slack interruption requirement.

<a id="k10"></a>

## K10 â€” Edit and test through VS Code SSH

Open the existing environment through real VS Code Remote SSH and the private
SSH proxy, using VS Code's extension test runner. Save an edit in `/workspace`,
execute its test through a task scoped to that remote workspace, and independently
verify the file and test outcome. Close the first client, observe its exit, and
reopen the saved SSH alias for a second distinguishable edit and test. Preserve
environment, primary, storage and boot identity throughout.

Test wrong and replaced host keys, stale environment generation and unauthorized
user access separately. Prove permitted owner loopback forwarding and denial
outside the native SSH policy in hosting section 9, including the Hub key's
forwarding restriction. Preserve pinned host identity and the outer proxy's exact
current primary/port binding. No public listener or resident workstation bridge.
Closing and reopening the client does not establish automatic outage recovery.
No separate offline-originating-client repetition is required.

<a id="k11"></a>

## K11 â€” Replace the primary Pod and preserve installed tools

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

## K12 â€” Recover Hub and Controller independently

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

## K13 â€” Recover lost replies without replaying uncertain work

Interrupt API replies before/after create, delete, exec, upload and turn completion.
Reconcile lifecycle effects by their original operation/UID rather than retrying
under a new identity. Use one fsynced increment canary to prove a turn runs once.
Unknown task completion remains explicit; no automatic task, exec or upload replay.
Native history and a distinguishable next edit prove continuation without claiming
that an interrupted live turn migrated transparently.

<a id="k14"></a>

## K14 â€” Separate credentials and API authority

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

## K15 â€” Enforce baseline network and peer isolation

With CNI NetworkPolicy enforcement disabled, run positive-control traffic and
denied traffic from the runtime user, default sudo, project hooks, Codex/app-server
tools with forced bypass and owner exec. Deny other environments, system/engine addresses,
hosting API, nodes, metadata and undeclared ingress through routed, bridged and
Service paths. Real Hub SSH succeeds; API forwarding alone is insufficient.
Both modes install/read back/compare the program before opening. Launch creates
no responder or probe Pod and sends no packet probes. Neither agent identity can
alter/bypass rules; denied IPv6 has an actual reachable positive control.

<a id="k16"></a>

## K16 â€” Honor automatic copy live and authentication bindings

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

## K17 â€” Reject incompatible requests with an exact reason

At registration, exercise incompatible requests expressible through the public
project contract, including container-engine access and selected Codex endpoints.
Reject each with its precise incompatibility before effects. Separately verify
closed-schema rejection of forbidden authority fields. Strong restrictions with
no public setting are fixed runtime invariants, not registration options. Verify
running-grant immutability, update activation and connection restrictions at their
own execution boundaries; valid declarative settings remain subject to the required
stop/fresh-start or update deferral behavior. Add no settings solely for testing.
Default Docker grants remain accepted but ineffective/reported. Unknown fields,
malformed identity, unsafe source authority and unqualified runtime/storage fail
closed; no weaker profile is selected.
Logical IDs/session names retain the shared accepted grammar.

<a id="k18"></a>

## K18 â€” Clean partial failures by original ownership

Inject pull, claim/provisioning, scheduling, filesystem preparation, network,
shared setup and private clone failures at successive creation boundaries. Report
the exact phase; never claim Ready. Retain the journal's original creation identity
and reconcile missing replies. Authorized cleanup removes only selected owned
resources and environment-lifetime storage, preserves retained scopes and foreign
objects, and releases quota only when absence is confirmed. Forbidden/timeout is
unknown, never absent. No orphan helper or unprotected executable Pod remains.

<a id="k19"></a>

## K19 â€” Survive API and provider outages

Interrupt hosting API, Slack, model and package endpoints independently. Existing
work follows its dependency semantics without restart storms or blind replay.
Restore each path and resume the same task. Expired watches relist with bounded
memory; projected credentials refresh; cancellation closes streams/threads.
Read outages do not become resource absence or successful cleanup. An unavailable
update service cannot break the current verified runtime.

<a id="k20"></a>

## K20 â€” Enforce quotas resources and full storage

Set total/running quotas to two/one and race requests, including partial/uncertain
creations. Prove atomic reservations and exact release. Exercise CPU/memory bounds,
OOM and full environment/Controller/Hub storage. Failed durable writes cannot be
acknowledged as committed. Expose the bounded reason, preserve prior durable state
and keep unsafe boots closed. Measure bounded queue/output/scratch behavior.

<a id="k21"></a>

## K21 â€” Recover node death automatically and block partitions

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

## K22 â€” Renew and revoke private credentials automatically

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

## K23 â€” Activate Codex updates with preserved tools and task

Install a tool with sudo and start a real default task. While busy or activity is
unknown, stage the verified update once and defer activation. At observed idle,
stop Codex, switch to the durable staged version and restart it inside the same
Pod. Verify unchanged Pod UID, usable installed tool, workspace and upstream thread,
then perform a second useful edit through the official interactive CLI. Also prove
a fresh native headless task completes; headless resume across the automatic
update is not guaranteed under FR-CODEX-004-HEADLESS. Default agent writes to
Codex files are allowed.
Unrelated operating-system processes do not prevent checking the managed
app-server's identity or its thread/background-command activity.
Exercise invalid package, lost reply and recoverable activation failure. Strong
running work reports deferred. At the next start the closed supervisor verifies the
staged package against the Controller's digest and switches during PrepareOpen,
as UID 1000 with no capabilities; a modified package is refused and the previous
version stays. Successful preparation precedes the final actual network/policy
read-back and bounded token-bound Open. A failed activation produces no successful
preparation token, even if a late failure followed package selection. Repeating
an identical successful preparation while Closed does not reactivate the package;
it invalidates the earlier token and requires fresh final observations.

<a id="k24"></a>

## K24 â€” Upgrade and roll back compatible system state

Upgrade immutable Controller/Hub artifacts with a supported state version; healthy
environments and their disks stay intact. Verify same-thread useful continuation.
Rollback only when retained state is compatible; otherwise refuse and preserve the
retained state. No automatic project-image rollout, duplicate RuntimeId writer
or silent downgrade occurs. New image recreation follows explicit selection and
the accepted environment/volume lifetime rules.

<a id="k25"></a>

## K25 â€” Measure launch latency and resource budgets

Use the ordinary development and profiling guidance for feedback measurements.
Collect representative observations for the affected paths; report actual counts
and incomplete coverage without requiring a complete baseline before optimization.
For complete K25 qualification, the series are warm existing-environment start,
Codex-client attachment through `spacesuit launch --connect`, SSH-shell attachment
through the supported Spacesuit SSH path, and status. Both attachment series target
an already running, ready environment. Record exact commands, readiness/completion
boundaries and sampling method. Report individual timings for small samples;
report p50/p95 only when supported by that method and sample size, with the count.
Measure shared launch on Docker first for its qualification and compare Kubernetes
with a bare Pod using the same image/storage and no product logic. These complete
series and controls belong to an explicitly requested qualification campaign.

Report against non-blocking p95 targets of start 15 s, Codex-client attachment 6 s,
SSH-shell attachment 6 s, and status 1 s, with each attachment target assessed
independently. Report every launch against the 2â€“3 s goal as well. A latency target
miss alone does not fail K25; required measurement, automation and useful-work
evidence remain acceptance conditions. Report first pull, first provisioning and
storage attach separately. For the owner-selected private qualification on
2026-10-20, cold start uses the immutable image already imported locally: create
a fresh environment and storage, measure first provisioning and seeding, and
prove useful readiness. Record the local image/cache state; remote-registry
download is outside this qualification and is not a missing acceptance result.
Time each necessary start step, overlap, policy preparation
and filesystem work; state each wait's reliability reason. Verify event-based readiness
and no per-start runtime recopy/reverification. The separate resource campaign
measures ten-minute idle and active product resources separately from the
cluster/storage fixture; the existing CPU/RSS bounds remain required for qualification.
Ten minutes is the observation target, not a minimum telemetry-coverage gate.
Report actual elapsed time, source coverage and sample counts. Ordinary sampling
lag or a short window does not fail otherwise useful measurements or require a
repeat; evaluate the available CPU/RSS observations and state any unavailable metric.
Harness measurement durations, telemetry collection deadlines, API round-trip
timings and requested sample counts are not pass/fail gates. End collection at
the observation target without extending it to fill a coverage quota, let an
in-flight useful-work operation finish, and retain partial observations when
telemetry is unavailable. Bounded waits prevent hung operations; successful
completion is not rejected merely for crossing a measurement window. Actual
operation, identity, security, cleanup and CPU/RSS failures remain failures.

For the approved optimization, record before/after results with the same commands,
completion boundaries, workload image/storage, native and managed Codex versions
and cell conditions, including build profile/toolchain and cache state. Identify
candidate revisions, changed product artifacts and local amendments. Count actual
API reads/mutations, exec sessions, engine and Controller exchanges as observations
by fixed category and operation window, including preparation and observation.
Report native and Controller timing coverage explicitly; incomplete or unmatched
windows are partial
diagnostics, not a complete baseline or an implementation blocker. Apply the ordinary
profiling rules to incomplete capture and shared request totals. Keep readiness
timing separate from subsequent useful-work proof and overlapping phases separate
from serial critical-path time.
Use bounded existing instrumentation without raw requests, content or credentials.
Report observed timings, supported distributions, remaining target misses and
measured causes; remove temporary instrumentation after retaining concise results.
Reduced request counts must preserve K31/K33/K35 and all ownership, admission and
uncertainty checks.

The owner-approved freshness, bounded PID-1 SIGTERM and initial-authentication
ordering corrections permit one narrow exception to identical workload images
for this comparison: replace only
the admission-supervisor binary at `/spacesuit/admission-supervisor` and
`/usr/local/bin/spacesuit-admission-supervisor`, over the identical immutable parent.
Keep all base packages, managed/native Codex, storage, commands, completion
boundaries, toolchain/build profile and cache conditions matched. Record both image
digests and supervisor binary identities, and measure each arm's bare Pod with
that arm's same image/storage. Report this as the combined safety and performance
change; differing supervisor binaries cannot establish an isolated causal effect
of RPC reduction. Record preparation, final read-back and Open time, including
expired-attempt failures; high transport latency never waives the admission bound.
The focused TERM candidate uses the exact current parent recorded in the delivery
plan and changes only these two binary paths. Record its seed-handoff observation
separately, with useful readiness, unchanged termination grace and actual physical
fencing. This bounded observation makes no full K25, security-campaign, T008 or
G12 completion claim and requires no Controller, CLI, base-package or Codex upgrade.

<a id="k27"></a>

## K27 â€” Completely uninstall or explicitly retain installation state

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

## K28 â€” Preserve selected external Kubernetes access

Use one separate bounded target cluster with a synthetic ConfigMap namespace.
Project-selected credentials permit only that declared external scope. Real Codex
work reads/changes the allowed object and verifies it; unrelated external objects
and hosting API/credentials remain inaccessible. Read-only selection refuses writes.
Never reuse hosting authority as project authority; remove only owned fixtures.

<a id="k29"></a>

## K29 â€” Preserve optional collaboration authorization

Collaboration is off by default. Submit a valid collaboration-environment readiness
registration for the exact current environment and require refusal at the
unconfigured collaboration gate. Separately cross an actual `EnvironmentSession`
identity and require refusal, then prove the exact authorized route still works.
Compare inactive collaboration state and environment, boot, process, storage and
routing identities before and after. Two ordinary native edits and independent
tests on the same actual upstream thread bracket these denials and prove useful
work continues.

If advertised, require G11 and real authorized cross-session
useful work under existing permissions, routing, state and cleanup rules. Unauthorized
peers cannot gain filesystem, network, runtime or session authority. Optional feature
absence cannot skip the required default-off denial assertions.

<a id="k30"></a>

## K30 â€” Remove only exact owned resources and environment storage

Preview selected resources, confirm ordinary removal and inspect exact identities.
Only environment removal deletes its StatefulSet; Kubernetes claim ownership with
whenDeleted=Delete and whenScaled=Retain deletes its disk without a timer and the
storage reclaim policy deletes underlying data. Separately retained volume scopes
and unselected source claims remain. Pod deletion/stop never deletes that disk.
Reject changed UID/resourceVersion, stale session/generation and foreign collisions.
Remove protection only after confirmed quiescence; missing proof remains pending.
Check all canaries, helpers, streams, quota reservations and selected resource absence.

<a id="k31"></a>

## K31 â€” Prove shared implementation and Docker behavior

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

## K32 â€” Qualify candidate artifacts and freeze support claims

Verify immutable image identities, SBOMs/licenses, dependency/MSRV bounds,
installation instructions and clean secret/public-content scans. Public image
delivery and image/release signatures are deferred to public-release preparation.
Run trusted full specification validation at the candidate head.
Qualify every case under the evidence-reuse and sequencing rules above, using the
specified execution mode in the frozen cell, and report every assertion. G12 may
cover only fully passing cells, independently of G9; missing prerequisites,
required automation or owner-manual
evidence are visible BLOCKED results. Do not claim physical power/storage-array or
production-HA qualification from containerized workers.

<a id="k33"></a>

## K33 â€” Admit strong work from current read-back

Register a compatible strong project. Trace environment and policy-Pod creation,
delivery of the environment address to the policy services, primary startup, both
program installations/read-backs, closed PrepareOpen, final actual primary and
policy read-back after its token, and one token-bound open call. The policy Pod is
created together with the environment Pod and overlaps container/rule work; its
listeners open only after it has the environment's address and its baseline;
opening waits for matching rules and ready protected policy services. No launch
probe runs. Test wrong/stale digests, new engine incarnation and changed Pod/container
identity: remain closed. Verify the protected supervisor's canonical monotonic
freshness boundary, missing/changed/expired tokens and exact committed replay
without another transition or child. In the existing bounded fault journey, delay
an otherwise valid Open beyond the bound after final read-back: one sent Open is
refused and independent inspection proves that same boot Closed without a child.
Refresh its identical successful preparation, require new final read-back, and
prove the replacement-token positive control on the same boot and resources.
Every new boot starts closed. Prove non-root/zero-capability/
no-escalation authority, Codex work with forced bypass, real edit/test and real Slack Fresh.

<a id="k34"></a>

## K34 â€” Prove allowed servers ports and protocols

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

## K35 â€” Verify drift loss exact binding and bounded cleanup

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
