# WP-026: Kubernetes implementation and bounded verification

Implementation and qualification remain in progress. Installation, shared
Controller execution, native commands, strong policy services and running workspace
export are connected. The evidence below establishes only its stated bounds;
complete public-command and real-client acceptance and G12 remain open.

## T003 completion with private candidates

T003 is complete under the current private, unsigned candidate scope. Public
image distribution, anonymous-registry CLI setup and release signing are deferred
to public-release preparation. The following evidence covers the installation
stage; it does not close complete environment/client acceptance or G12.

| Installation scope | Evidence |
|---|---|
| K01/K03: setup and reconciliation | The shared product setup sequence installed the three namespaces, storage, authority, node engines, Controller and Hub. Retained reinstall preserved runtime/namespace/claim identities and left environment compute stopped. Explicit native launch recovered the workspace; setup while running preserved all owned Pod UIDs and data. Existing added-node and three-node qualification results cover automatic profile arrival and storage/packet prerequisites. |
| K02/K17: invalid targets and prerequisites | Existing native missing-context/unavailable-image refusals, namespace/ownership and API-fault checks, single-installation tests and closed schema/plan validation remain applicable. Synthetic API-fault cases retain their stated scope. |
| K14/K22: authority and certificates | Existing installed bidirectional control, 26 unauthorized API refusals, automatic renewal/revocation, interrupted publication recovery and independent Hub lifecycle results remain applicable. |
| K27: installation retention and removal | The expanded installed case passed retained removal, shared setup/reinstall and running reconciliation, then interrupted and resumed public full removal. Runtime bindings, all four claims, environment StatefulSet, workspace bytes, source originals and the foreign canary were checked. Independent cleanup returned the fixture to its exact baseline. |
| K32: installation artifact checks | Existing dependency/MSRV, license, image/lockfile scan and packaging checks remain applicable. The four-image private publisher passed its 19 local tests; signing and public delivery are deferred. |

The existing removal case now exercises the same setup implementation used by
`runtime add`. Only image lookup receives the already imported immutable fixture
pins; the public entry point retains its existing registry verification. No new
test service, dependency or framework was introduced.

At `2140568` with these scoped amendments, trusted full specification validation
passed in 415.54 s. `cargo test --locked -p spacesuit-runtime --lib --quiet`
passed 109 tests with 20 live cases excluded (36.29 s). The single live command
`cargo test --locked -p spacesuit-runtime --lib installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall -- --ignored --exact --nocapture --test-threads=1`
passed in 935.85 s after 34.48 s compilation, with no skipped assertions.
Independent inspection found three original schedulable nodes, four baseline
namespaces and no remaining volumes, node profiles, owned API objects or native
fixture processes. The earlier invocation stopped after successful setup because
the Git fixture image setting was omitted; public uninstall restored the baseline.
The corrected case starts that fixture before cluster effects.

## Candidate checkpoint checks

Shared environment-state and compatibility-report validation now accept the
contract's Kubernetes provider as well as Docker. Both validators previously
rejected Kubernetes before status could be rendered. The six operations-contract
tests passed, including both supported providers and an unknown provider through
state validation, report construction and report validation. Runtime
all-target/all-feature Clippy passed in 26.25 s.

The following admission-status repair retains the actual initial admission and
later observations in the existing provider record. Only a validated initial
apply and completed closed-to-open transition establish admission history;
later missing history stays unverified. API, engine and policy observation loss
retain the same boot's historical proof with degraded status, while positive
protection mismatch still triggers normal stop. Shared Controller inspection
persists the observation before acting and carries it to public status and
diagnostics. A confirmed stop remains stopped even without admission history,
and Controller recovery reconciles a retained stop after reopening. No public
schema, service, store or dependency was added. The following local changes also
map revocation and cutoff/halt evidence into the existing quiescence record and
persist exact stop progress before a possibly lost provider reply. Installed
public-status and complete quiescence qualification remain open.

Current observation-loss changes refuse boot effects when no namespace engine
can be observed, retain hard evidence errors across later transport failures,
and distinguish HTTP exec denial from unavailable API transport. Policy control
uses an empty, dedicated exit status only for recognized local socket loss;
malformed input, malformed replies and generic command failures remain errors.
Admitted work retains its historical proof and reports policy unavailability,
while authority-changing callers still refuse the unavailable service.

The six Linux policy socket tests passed with no ignored cases (3.31 s):
`cargo test --locked --release -p spacesuit-provider-kubernetes --lib network::policy::process::tests:: -- --test-threads=1`.
They ran through the production Controller Dockerfile's build stage plus a
temporary test stage containing the existing shared plan fixture, using
`docker buildx build --builder desktop-linux --platform linux/amd64 --progress plain --target policy-socket-tests --no-cache-filter policy-socket-tests --output type=cacheonly --file target/wp026-policy-socket-tests.Dockerfile .`.
Both task-owned temporary build files were removed afterward. The first test
stage attempt failed because the shared fixture was absent; no tests ran in that
attempt. This result covers socket behavior, not a production image export or
installed outage qualification.

Initial SSH readiness now reuses its own fresh admission inspection for process
lifetime validation, removing a duplicate immediate inspection. The final fresh
lifetime check remains. The timing benefit has not yet been measured. With this
change, Kubernetes checks passed 98 unit tests and 30 contract tests. After the
cleanup halt-proof regression was added, the combined provider/Runtime library
and binary run passed 99 provider, 108 Runtime and five Controller tests; 13
provider and 16 Runtime live cases were explicitly ignored. The native CLI suite
passed 172 unit and 10 additional tests, with four live cases ignored. The eight
focused core admission tests also passed. Four-package all-target/all-feature
Clippy passed in 42.82 s, and formatting and whitespace checks passed.

The initial Runtime run exposed a fixture error: its noncanonical environment ID
was rejected before the intended stop checkpoint. Both new checkpoint tests now
use the existing canonical Fresh fixture; no production validation was relaxed.
The successful rerun proves the stop effect, durable checkpoint, Controller
reopen, eventual settlement and idempotent receipt, together with unrelated
effect/ownership refusal. Cleanup observation additionally proves exact halt
before recording a revoked environment as stopped and retains that proof through
partial resource deletion.

Full trusted specification validation passed at
`09625596fd45354eb0d4a46aa546a14aac84a0a0`: validator exit 0, 405,819 ms,
with the pinned base and enforcement root recorded below. The clean-source native
CLI build passed in 66 s; its executable SHA-256 is
`1df6c777389936469c71a0f70f644c715305992b51e626cd1d3030e41a4b5353`.
The full production image command also passed:
`docker --context desktop-linux build --platform linux/amd64 --progress plain --tag spacesuit-runtime-controller:wp026-observation-0962559 --file images/runtime-controller/Dockerfile .`.
The Controller index is
`sha256:5bf1b3c31119fbae4ca738800bb3dd341c96177f49ca916a33e51fc330612c15`
and its amd64 manifest is
`sha256:adee53da196783f47b8d92a600b854782d0fa39a694172add4f704c6024185c7`.
Engine, Hub and base pins remain unchanged. These builds do not establish
installed outage or final resource qualification.

The first current-candidate API-loss invocation,
`cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::controller_loss::registered_model_control_continues_during_api_observation_loss -- --ignored --exact --nocapture --test-threads=1`,
failed after 931.68 s during endpoint preparation, before applying the partition.
The node's AWK command did not split NUL-delimited process environment records.
A synthetic canary reproduced the missed read; converting delimiters with `tr`
before the exact field filter returned only the two expected endpoint fields.
The fixture reader was corrected without changing the product or endpoint checks.
Public uninstall and independent cleanup passed: four base namespaces, zero
PersistentVolumes, no owned profiles on three nodes and zero native processes.
No API-loss behavior is qualified by this failed attempt.

The same command at `39c84a3` then reached the installed partition and degraded
admission checks, but failed the credential-refresh receipt assertion in 958.88 s.
The combined assertion did not retain its outcome, error code or retryability,
so it does not establish that credentials were delivered or identify the refused
request's path. Those three bounded fields are now reported on assertion failure;
the expected refusal is unchanged. The analogous policy-outage assertion uses
the same bounded diagnostics. Public uninstall completed, and independent checks
confirmed the four baseline namespaces, zero PersistentVolumes, three original
nodes without owned profiles or API-partition residue, and zero native processes.
API-loss continuation remained unqualified after this attempt.

The diagnostic rerun at `fa99295` failed in 1,011.57 s with the exact receipt
`Failed / RTC_RUNTIME / retryable=false`; the assertion expected `retryable=true`.
Shared maintenance was resolving the originating Windows authentication-file
path on the Linux Controller just to read the delivery mode. That host-path
validation refuses the already transported input before provider inspection.
Maintenance now reads only declared delivery metadata while native capture keeps
its original source-path validation. The expected API-loss refusal remains
unchanged. Public uninstall and independent cleanup again
confirmed four baseline namespaces, zero PersistentVolumes, three original nodes
without owned profiles or API-partition residue, and zero native processes.

The focused regression,
`cargo test --locked -p spacesuit-runtime --lib runtime_control::tests::authentication_refresh_uses_transported_delivery_and_preserves_input_validation -- --exact --nocapture`,
failed with the original maintenance implementation (`retryable=false` instead
of `true`) and passed with the correction (one test, 1.55 s). It exercises actual
maintenance with a foreign-platform absolute source: a valid transported snapshot
reaches only provider inspection, while missing and unbound snapshots fail before
any provider call. Independent source review, formatting and whitespace checks
passed. Installed API-loss continuation still requires the rebuilt candidate.

Follow-up checks passed: `cargo test --locked -p spacesuit-core --lib projections:: --quiet`
ran all 30 selected projection tests (2.96 s), and
`cargo test --locked -p spacesuit-runtime --lib --bins --quiet` passed 109 Runtime
tests (30.37 s) and five Controller tests; 16 live cases remained explicitly ignored.
Four-package all-target/all-feature Clippy passed in 35.15 s; repository formatting
and whitespace checks passed.

Trusted full specification validation passed at
`87e75b5dd00a3ca51582e6d110125530b122c831`: validator exit 0, 401,497 ms,
with the same pinned base and enforcement root. The native build,
`cargo build --locked -p spacesuit-cli --bin spacesuit`, passed in 62 s from
that clean source. Its executable SHA-256 is
`71d91c2d71e21863f4e0a7d5d6e8cba15ef1d772676719da4fa449f9f1b4184d`.
The full production Controller image build also passed:
`docker --context desktop-linux build --platform linux/amd64 --progress plain --tag spacesuit-runtime-controller:wp026-auth-87e75b5 --file images/runtime-controller/Dockerfile .`.
Its index is
`sha256:00639b19005a716001f0e805ffffbf13cebbaaffea37317901c87d8576c2e17c`
and amd64 manifest is
`sha256:815c23ea7f97388ea86296bf82b314dcc367ef66db738edf88ff086aa53f7e9b`.
Direct k3d import and exact digest verification/aliasing passed on all three nodes.
Engine, Hub and base pins remain unchanged. The pre-retry cluster baseline again
contained only the four standard namespaces, no volumes, no owned profiles or
API-partition directories on the three original nodes, and no native processes.

The API-loss invocation against that candidate failed after 1,075.32 s with
`OPS_BACKEND_FAILURE`: a public `exec` launch returned `Conflict`. Source tracing
identified a deterministic mismatch at the fixture's final extra activation:
`exec --registered-project` submits a new launch for the original environment,
while this case deliberately preserves another session's uncertain creation
until removal. The shared command diagnostic did not capture its caller, so this
failed run is not an acceptance result. Only the API variant now omits that extra
activation; its preceding exact retained connection, authenticated same-thread
reconnect, unchanged receipts, identity checks and independent useful-work tests
remain required. Controller- and engine-loss variants retain the extra public
activation check. Formatting, whitespace and independent source review passed.
Public uninstall and independent cleanup confirmed four baseline namespaces,
zero PersistentVolumes, the three original nodes without owned profiles or
API-partition residue, and zero native processes. The next attempt uses the same
production image and CLI with the corrected fixture.

The same API-loss command at `221c9f4`, with `RUST_BACKTRACE=1`, then **passed**:
one test, zero ignored, 1,153.34 s. The test executable SHA-256 was
`4cda7af8255e331a93014c3f99c538c41b04bac02b49725dbc62530d05b18eb0`;
the production Controller and CLI remained the `87e75b5` builds above. The exact
Controller-only partition matched API traffic and public status retained degraded
historical admission. Valid changed-credential refresh was refused before delivery;
fresh launch remained uncertain without new workload objects or access. Actual
model edits passed immutable independent tests during the outage, including steer,
interrupt and authenticated reconnect on the same boot and upstream thread.
Restoration verified the original healthy admission, unchanged credentials and
receipts, exact resource/claim identities and no replay. Public uninstall passed;
independent checks confirmed four baseline namespaces, zero PersistentVolumes,
the three original nodes without owned profiles or API-partition residue, and
zero native processes. This is bounded API-loss evidence, not other fault domains,
native-client acceptance or a complete K35/G12 verdict.

The separate engine-observation-loss invocation at `281750f` also **passed**:
`cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::controller_loss::registered_model_control_continues_during_engine_observation_loss -- --ignored --exact --nocapture --test-threads=1`.
It ran one test with zero ignored in 1,073.53 s, using the same production pins;
its test executable SHA-256 was
`bece28a3e4de911f3f25df31fc500524a9e04e492385ae872cb041905f66e437`.
Removing only the Controller's engine-exec permission left API observations and
workload authority intact. Changed-credential refresh and fresh launch were
refused with the specified receipts; fresh launch failed definitively because
API inventory could still prove absence. Public degraded status, real model edits,
steer, interrupt, authenticated reconnect, immutable independent tests and exact
boot/process/claim/credential identity all passed. Exact Role restoration recovered
healthy admission without replay; the final public activation also passed. Public
uninstall and independent cleanup confirmed the four baseline namespaces, zero
PersistentVolumes, the three original nodes without owned profiles or API-partition
residue, and zero native processes. Other fault domains and complete acceptance
remain open.

The installed drift recovery command at `9a1989b` **passed**:
`cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::controller_loss::drift::registered_drift_halts_and_recovers_with_retained_public_proof -- --ignored --exact --nocapture --test-threads=1`.
Both default-allow and default-deny completed within one test, with zero ignored,
in 1,890.15 s. The test executable SHA-256 was
`b82e9e1a903950064fa990f728916fd2cb040a790eee14590cf0082552451bfa`;
the production Controller and CLI remained the `87e75b5` builds above. Observed
time to normal halt was 33,580.498 ms and 69,831.780 ms respectively; these are
not packet-cutoff measurements. The Controller normally stopped the exact workload,
and public cutoff/halt proof survived Controller restart. Fresh admission preserved
claims, filesystem work and the upstream thread, refused the old boot's transport,
and made an independently tested edit without replaying the interrupted command.
Both public uninstalls passed. Independent final checks confirmed four baseline
namespaces, zero PersistentVolumes, the three original nodes without owned profiles
or API-partition residue, and zero native processes. Policy outage, the separate
packet-cutoff check and complete K35/native-client acceptance remain open.

The policy-outage attempt used that same frozen executable:
`target/debug/deps/spacesuit_runtime-639f0590ce7b68a0.exe installation::live_tests::model::controller_loss::policy::registered_policy_outage_preserves_admitted_work_and_control --ignored --exact --nocapture --test-threads=1`.
It failed in 752.07 s during the healthy-route baseline, before applying the fault.
The backtrace identifies that compound probe, not its first failing subcommand.
Source review found a deterministic fixture mismatch: all IPv4 DNS destinations
are redirected to the governed resolver, so an explicit alternative DNS address
must return the same bounded synthetic answer while healthy. The fixture had
incorrectly required failure. Its corrected healthy check requires that exact
answer; during outage both DNS queries still must fail, and direct upstream TCP
remains denied. This follows FR-NETWORK-CONTROL-002-EGRESS AC-9 without changing
production behavior. Independent review, formatting and whitespace checks passed.
Public uninstall and independent cleanup confirmed four baseline namespaces,
zero PersistentVolumes, three original nodes without owned profiles or partition
residue, and zero native processes. Policy-outage behavior remains unqualified.

The corrected-baseline retry failed in 845.52 s at retained-control reconnect.
Its Runtime test executable SHA-256 was
`b70882502807ad0c4a987fcd4e9f2fc3e1f05bce29fe7641deab733b5d815022`;
production pins remained unchanged. Healthy route checks, fault injection,
degraded status, exact boot/rule/claim/credential preservation, independent local
work and steering passed before the failure. The fixture dropped its tunnel and
called `RemoteTunnel::start`, which correctly refused a new route during policy
loss. It now saves the original endpoint and bearer in memory and uses
`RemoteTunnel::resume`, preserving the ADR-013 same-boot grant and the provider's
per-connection identity verification. Independent source review confirmed this
fixture error; no production change was needed. Public uninstall and independent
namespace, volume, node-profile, partition-residue and native-process cleanup
passed. Interruption, credential refusal and restored-policy continuation remain
unqualified until the complete case passes.

The retained-route rerun passed: one test, zero failed or ignored, 939.07 s,
using the same direct test command and Runtime executable SHA-256
`865a1557a0135855e4600ea40def71421d2013973ec1992a61fa2170ca1b9cac`.
Production Controller, engine, base and CLI pins remained unchanged. Actual
policy-process loss made the governed DNS and cached gateway routes unavailable
without direct fallback. Independent local work, exact boot/rules/claims/credential
preservation, degraded public status, steering, authenticated retained-route
reconnect, interruption and new-credential refusal all passed. Restoring that
same policy task returned healthy observation without a boot change; an actual
model edit on the same upstream thread passed independent immutable tests and
history checks. Public uninstall passed. Independent cleanup confirmed four
baseline namespaces, zero PersistentVolumes, the three original nodes without
owned profiles or partition residue, and zero native processes. This qualifies
the bounded policy-outage journey, not model inference through a stopped gateway,
the separate packet-cutoff case or complete K35/native-client acceptance.

The separate packet-cutoff case then passed on the same candidate pins:
`cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::namespace_engine_installs_inspects_cuts_drift_and_removes_one_target -- --ignored --exact --nocapture --test-threads=1`.
It passed one test, zero failed or ignored, in 165.83 s after 59.09 s compilation.
The engine executable was independently verified from the pinned image as
`sha256:483f6d256c35699d1cbbf6712ae9eb108edfb87b83a83109cfb9283981342431`.
The provider test executable SHA-256 was
`66252eafbb8dcd8329431ad31f2634c17dd384af1c853ec2ce719e1bb6ba277b`.
Before drift, the held stream delivered bytes. After drop-all, its same origin
socket offered new bytes while the peer remained alive and its read timed out.
Exact target removal, repeated removal and node-profile cleanup passed. Independent
final checks confirmed baseline namespaces, zero volumes, the original three nodes
without owned profiles or partition residue, and zero native processes. Broader
protocol/origin and complete K35 acceptance remain separate.

The bounded K20 native quota fixture is implemented. It races two native launches
under the specified two-total/one-running limit, verifies exact-key replay and
stable quota refusals, then checks stop/removal capacity release with unrelated
claims preserved. It uses synthetic prepared registrations without sign-in,
an optional test-only quota arrangement in the existing installer, and public
uninstall with exact inventory/profile cleanup. It adds no production component.
`cargo test --locked -p spacesuit-runtime --lib --no-run` passed in 39.37 s,
including this fixture and the corrected policy baseline. Schema, trace,
formatting and whitespace checks passed.

The native quota case subsequently passed in 674.93 s: one test, no failures or
ignored cases. The exact invocation was
`./target/debug/deps/spacesuit_runtime-639f0590ce7b68a0.exe installation::live_tests::quota::native_launch_race_and_retained_quota_release --ignored --exact --nocapture --test-threads=1`.
The test executable SHA-256 was
`24af407833a4e1ec3c15dd572db91523dc0a4146a4d0cd25b617b8329f244991`,
using the unchanged private CLI `71d91c2d`, Controller `00639b19`, engine, base and
Hub pins recorded above. Exactly one concurrent request was admitted; keyed
replay preserved receipts and effects. Stable running and total refusals, retained
stop, full removal and fresh-key admission passed with unrelated claims retained.
Public uninstall and fixture identity checks passed. Independent final checks
confirmed four baseline namespaces, zero volumes, the original three nodes,
no owned profiles or API-partition residue, and no native fixture process.
This result does not qualify uncertain creation, OOM or full-storage behavior.

The K21 worker fixture is implemented with a bounded API-control partition,
independent writer observation, exact Docker worker death, UID-fenced Node removal
and ordinary Pod release before automatic recovery. It verifies fresh admission
on the other worker, retained disk/tools/markers and upstream history, useful
model continuation, and fenced worker rejoin before public uninstall. It adds one
test module and registration, without production changes. Source review, schema,
trace, formatting and whitespace checks passed. The Runtime library suite passed
109 tests with 18 live cases explicitly ignored in 29.37 s after 43.35 s compilation;
Runtime all-target/all-feature Clippy passed in 45.90 s. This compiled snapshot
also contains the quota and retained-policy-route corrections. At that snapshot,
the worker case had not passed live; safe release and automatic migration were unqualified.

The first worker invocation failed during setup after 377.84 s, before applying
the partition or stopping a worker:
`./target/debug/deps/spacesuit_runtime-639f0590ce7b68a0.exe installation::live_tests::model::controller_loss::worker::registered_model_recovers_after_fenced_worker_death --ignored --exact --nocapture --test-threads=1`.
Full Node responses exceeded the fixture's output capacity because they included
the accumulated cached-image inventory. Public uninstall and independent checks
restored the three original schedulable nodes, four baseline namespaces and zero
volumes, profiles, API-partition residue or native processes. A shared fixture
query now requests only identity, scheduling, readiness, addresses and version
fields, retaining absent observations. Its live read returned all three nodes in
4,307 bytes. Worker, OOM and external-access node observations use that query;
worker scheduling patches also request only a name receipt. No production bound
or behavior changed. Compilation passed in 37.52 s and Runtime all-target/all-feature
Clippy passed in 27.55 s. A corrected installed worker run remains necessary.

The second worker invocation passed its initial real model edit and independent
tests, then failed before the fault because the fixture required an init-container
status array that is absent from the admitted, seeded single-container Pod. The
run failed in 677.25 s; public uninstall and independent baseline cleanup passed.
The reader now requires main-container status while including init-container
status only when present. The OOM observer also requires a nonempty initial Node
UID, so absence cannot satisfy an unchanged-identity comparison. Source review
found no further Pod-shape mismatch. The combined Runtime/provider library
compilation passed in 41.45 s and both packages' all-target/all-feature Clippy
passed in 28.95 s. This run still supplies no worker-partition or recovery verdict.

The corrected worker case then passed in 846.09 s: one test, zero failures or
ignored cases, using the exact invocation above. The Runtime test executable
SHA-256 was `cf30ba003d65c7e50d1603119c56369d6e0aa28b2b4e3e5082370db501500f5d`;
the private CLI, Controller, engine and base pins were unchanged. An independent
writer continued through the worker's control partition, with the same admitted
boot visibly degraded and no successor. Exact Docker worker death and UID-fenced
Node removal preceded ordinary Kubernetes release and automatic Controller
recovery on the other worker. Fresh closed-boot admission, unchanged claims,
package and filesystem markers, unreplayed upstream history and a new independently
verified model edit passed. Cold worker rejoin preserved the single-writer fence.
Public uninstall and fixture identity checks passed; independent final checks
confirmed three schedulable nodes, four baseline namespaces, zero volumes, no
owned profiles or API-partition residue, and no native fixture process. This
qualifies the bounded K21 worker-partition/death/recovery journey on the private
candidate; it establishes no OOM, full-storage or complete G12 verdict.

Full trusted specification validation passed at
`d5041098c9cec610e1139b31a2bffd69ef9aa278`: validator exit 0, 402,858 ms,
using the pinned base and enforcement root recorded below. This includes the
quota and worker automation links; it establishes no additional live verdict.

The bounded K20 group-OOM fixture is implemented and linked. It requires actual
kernel OOM counters for the exact 4 GiB container/Pod, checks enclosing-worker
headroom and counter preservation, and observes automatic fresh admission before
retained-data and same-thread useful-work checks. The allocator and independent
observer are finite; cleanup owns their marker and the normal public uninstall.
Independent source review, schema, trace, formatting and whitespace checks passed.
`cargo test --locked -p spacesuit-runtime --lib --no-run` passed in 34.38 s and
Runtime all-target/all-feature Clippy passed in 29.85 s after a style correction.
Compilation included the pending test-only external-kubeconfig registration helper.
At that snapshot, no OOM live verdict or full-storage qualification was claimed.

The group-OOM case subsequently passed in 688.78 s: one test, zero failures or
ignored cases. Its exact invocation was
`./target/debug/deps/spacesuit_runtime-639f0590ce7b68a0.exe installation::live_tests::model::controller_loss::oom::registered_group_oom_recovers_automatically_with_retained_work --ignored --exact --nocapture --test-threads=1`.
It used the same `cf30ba00` Runtime test executable and unchanged private product
pins as the passing worker case above. At the canonical 4,294,967,296-byte limit,
the Pod's local counters advanced by 660 max events and two OOM events; the
container recorded five OOM process kills and one group kill. Enclosing-worker
OOM counters remained unchanged. Automatic recovery established a fresh healthy
admission before any useful command, refused the stale route, retained claims and
fsynced files, and continued the exact upstream history through an independently
tested new edit without replaying the allocation. Public uninstall and exact
fixture cleanup passed. Independent checks confirmed three schedulable nodes,
four baseline namespaces, zero volumes, profiles, API-partition residue or native
fixture processes. This qualifies the bounded group-OOM journey, not full storage
or the remaining K20 resource and uncertain-creation assertions.

The K28 selected external-access fixture is implemented with one separate
temporary k3d server, capped at 2 GiB during startup and two CPUs immediately
after creation before product/model work. Initial startup CPU is unqualified.
It reuses the hosting cell's cached immutable K3s image on a separate network,
projects only the selected target's scoped service-account token and CA, and
exercises distinct writer/read-only selections through actual Codex work.
Independent API checks cover exact object identity and data, denied unrelated,
cross-namespace and cluster-scoped access, read-only writes and hosting API
reachability. Public hosting-runtime uninstall precedes exact owned target
cleanup, with original hosting inventory, profiles and private runtime/project
records independently checked. It adds one test module and a narrow registration
helper, without production changes, new dependencies or retained evidence stores.
Source review corrected per-object kubectl JSON parsing and removed an invalid
assumption that Kubernetes omits its service-address environment variables.
Compilation passed in 39.27 s and Runtime all-target/all-feature Clippy passed
in 28.54 s. Live K28 behavior remains unqualified.

The first installed K28 invocation failed in 6.48 s before target creation or
Spacesuit installation:
`./target/debug/deps/spacesuit_runtime-639f0590ce7b68a0.exe installation::live_tests::model::external_kubernetes::selected_external_kubernetes_access_preserves_scope_and_read_only_authority --ignored --exact --nocapture --test-threads=1`.
Docker reported that all predefined address pools were fully subnetted. Independent
inspection confirmed no target containers, network or volumes and the unchanged
hosting baseline. The target now requests `10.238.28.0/24`, verified against current
Docker networks and host routes; Docker also rejects overlap at creation. This
test-only correction is included in the compilation below and still needs a live rerun. The credential-free
332-byte temporary ownership record remains retained because command policy blocked
its removal. No external-access or successful target-cleanup verdict was claimed
for that attempt.

K28 subsequently passed in 810.90 s at `8210bbf` with the test-only removal of
`--no-image-volume`. That k3d 5.8.3 option had caused the second attempt to fail
in 8.02 s during bootstrap, before product setup. Keeping k3d's image volume
requires no extra fixture code: the existing server-mount inventory captures its
identity and checks its removal. The successful command was:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::external_kubernetes::selected_external_kubernetes_access_preserves_scope_and_read_only_authority -- --ignored --exact --nocapture --test-threads=1
```

Compilation took 37.91 s. With the existing private candidates and kubectl
v1.37.1, real Codex work changed the allowed target ConfigMap and verified it;
the read-only selection read it and refused writes. Independent authenticated
checks passed for exact object identity/data, unrelated and cross-namespace
denial, cluster-scope denial, hosting API isolation and unchanged canaries.
Public uninstall removed both environments and their installation. Independent
inspection confirmed three original schedulable hosting nodes, four baseline
namespaces, no PVs, node profiles, API residue or native fixture processes, and
absence of the exact external target's container, network, image volume and
private directory. The two earlier credential-free ownership records remain
retained; this pass does not claim their removal or complete T004/G12.

Full trusted specification validation passed at
`53b5b181e82cf5acb423579876555348dad0dcd2`: validator exit 0, 390,567 ms,
using the pinned base and enforcement root recorded below. This includes the
OOM and selected external-access automation links; it establishes no live verdict.

The existing installed K22 renewal case now timestamps its first successful
bidirectional projected-credential readiness witness and requires the old held
Hub connection's observed retirement no later than that time. Waiting for closure
after recording success cannot satisfy this ordering assertion. Independent
source review, formatting and the combined compilation/Clippy checks above passed.
The stronger assertion passed at `ec1811b` in 512.81 s using the existing private
Controller, engine, base and Hub candidates:
`./target/debug/deps/spacesuit_provider_kubernetes-ac8ebb725804d414.exe network::live_tests::control::installed_private_control_survives_independent_hub_restart --ignored --exact --nocapture --test-threads=1`.
Independent cleanup found three generated node-profile files left by the fixture;
their prior absence, node ownership, creation time and matching content were checked
before exact removal. The fixture now uses the product's stop/claim/node-file
removal operations and the existing shared storage cleanup. That cleanup change
has not been rerun live. The remaining protected-work/authentication journey is open.

The installed K16 live-input fixture is implemented and linked to its security
testcase. It uses two prepared registrations with one selected live authentication
file, synthetic RO/RW and copied data, separate environment disks and six real
model turns. Exact finite pidfd guards prevent managed authentication writers from
racing the explicit full-source publication; the fixture stages current cluster
authentication privately before that explicit refresh. This is test preparation,
not a new synchronization behavior. Concurrent official refresh requests must
produce changed private tokens and an advancing refresh timestamp; RPC success
alone cannot pass. Homes, workspace, histories, shared inodes, continued useful
work, original cluster inventory and private-file cleanup are checked. It adds
one test module and a narrow common registration helper, without production
changes. That initial compiled snapshot did not qualify installed K16 behavior.

The installed K16 case passed at `d29e173` in 2,344.34 s after compilation in
32.47 s:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::live_inputs::registered_live_auth_shares_only_selected_file_and_preserves_private_work -- --ignored --exact --nocapture --test-threads=1
```

Both registered environments completed three independently tested edits on their
own upstream threads. The selected live authentication and RO/RW file aliases
shared their exact inodes; homes, workspaces, histories and copied files stayed
private. Removing host-source availability and restoring stale host bytes did not
overwrite cluster changes. Explicit full-source publication preserved the live
mounts' inodes and current authentication. Overlapping official account-refresh
requests changed private tokens and advanced the refresh timestamp; both tasks
then continued useful work. Public uninstall and exact private-file cleanup passed.
Independent inspection confirmed three original schedulable nodes, four baseline
namespaces and no PVs, profiles, API residue or native fixture processes.

That run used the prepared-registration helper. The helper now calls the native
project-preparation path, supplying only registry lookup from the private candidate.
This removes its duplicate plan/projection/authentication assembly and uses the
product's discovery validity window. Two owned temporary Compose files provide
the ordinary image-selection inputs and have exact cleanup. The public entrypoint
retains anonymous image resolution. The Runtime suite passed 109 tests in 31.25 s;
20 installed cases were explicitly ignored. Runtime all-target/all-feature Clippy
passed with warnings denied in 36.73 s. Formatting, schema and trace checks passed.

The K28 command above qualified this shared preparation path in 949.64 s after
compilation in 33.24 s, at `d29e173` with these preparation amendments. Both
registrations preserved the exact workload StatefulSet and claim inventory;
environments and their disks appeared only on subsequent execution. Actual writer
and read-only Codex work, independent boundary checks, public uninstall and the
independent clean hosting baseline passed again. An initial refactor attempt failed
in 476.98 s because Cargo's crate working directory had no Compose input; normal
cleanup passed. The fixture now uses its manifest-derived repository root rather
than the process working directory. The six-turn K16 result above retains its
original prepared-registration scope. Directory, invalid-input, private-Git and
source-failure results are reconciled in the K16 summary below.
Anonymous-registry CLI registration follows the public-image delivery deferral.

The shared source-boundary checks passed at `19041d4` with the focused test
addition: required missing sources fail, optional and disabled sources produce no
mount, traversal and target collisions fail, and capture rejects disappearance or
file/directory replacement after preparation. Selected live authentication accepts
the file positive control and refuses a directory. The existing projection suite
passed all 32 cases in 2.94 s with
`cargo test --locked -p spacesuit-core --lib projections:: --quiet`.
`cargo clippy --locked -p spacesuit-core --all-targets --all-features -- -D warnings`
passed in 49.11 s; formatting, schema, traces and diff checks passed.
An initial authentication fixture used copy-direction metadata with live mode and
was correctly rejected by the schema; correcting it to the specified bidirectional
mode produced the pass. These are host pre-publication checks, without cluster
resources, a new framework or production changes. Complete K16/T004 qualification
remains open.

The same capture test was extended at `a26bff1` with native file/directory symbolic
links and passed on Windows in 0.28 s after 31.10 s compilation:

```powershell
cargo test --locked -p spacesuit-core --lib projections::compile::tests::live_source_capture_refuses_disappeared_changed_or_linked_sources -- --exact --nocapture
```

Live preparation refused linked roots and parent paths, including the selected
authentication file; capture refused a linked child added after preparation.
Readable synthetic targets supplied positive controls, removing the child link
restored valid capture, and the unselected target stayed intact. The change extends
one existing test without a new fixture framework, dependency or production code.
Core all-target/all-feature Clippy with warnings denied passed in 18.72 s;
formatting, schema, traces and diff checks passed. This qualifies the shared host
boundary and does not claim another installed registration or lifecycle run.

The source-only installed failure case passed at `b96d2ed` with the focused test
addition in 543.04 s (36.62 s compilation):

```powershell
cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::inputs::live_source_failures_preserve_uncertainty_and_clean_exact_helpers -- --ignored --exact --nocapture --test-threads=1
```

Dropping the real API upgrade response interrupted one explicit refresh before
source transfer. The product returned uncertainty without retrying, removed the
helper with its selected UID, and preserved the source inode and bytes. A second
fault made the final cluster child an incompatible directory. Actual publication
wrote the first child, then failed visibly with uncertainty; the partial write and
directory identity remained. Ordinary seeding did not replay newer host bytes,
the independent source was unchanged, and every helper was removed. This covers
transport loss and a filesystem-aborted partial refresh, not a process-kill fault.
The earlier transport-only version passed in 459.21 s.

Existing installation-removal operations reclaimed claims, node files, namespaces,
roles and storage configuration. Independent checks found three schedulable nodes,
four baseline namespaces and no PVs, profiles, API residue, native fixture
processes or temporary source directories. Provider all-target/all-feature Clippy
with warnings denied passed in 8.54 s; formatting, schema and traces passed.
The test uses existing private images, SDK transport and fixture helpers, with no
production changes, dependencies, persistent services or retained raw evidence.
That fault case supplies only its stated portion of K16; T004 remains open.

The existing private-Git removal case now also uses shared native preparation and
source publication. Its small temporary Compose file supplies the imported private
image pin; the selected SSH key and known-hosts inputs remain synthetic. This
removes the duplicated plan/projection assembly. The same test retains its clone,
protected-key, offline-workspace, retained-reinstall and full-removal assertions.
No production code, dependency, new test case or fixture service was added.

At `22aecdf` with these amendments, the exact public-removal command recorded
under T003 passed in 880.27 s, after separate test compilation in 40.94 s.
Registration created no environment workload or disk. Public commands verified
the private clone's branch, origin, commit and contents, protected-key write
denials, offline dirty-work recovery and preserved identities during reinstall
and running reconciliation. Interrupted full removal and native cleanup retry
passed. Independent inspection found the original three schedulable nodes, four
baseline namespaces and no PVs, node profiles, API residue, native fixture
processes, Git fixture container or temporary source directory. Two unrelated
long-running containers sharing image ancestry were preserved; ancestry alone
was not treated as fixture ownership.

Runtime all-target/all-feature Clippy with warnings denied passed in 31.73 s.
Formatting, schema, traces and source review passed. The initial compilation
identified imports still used by the quota fixture; those imports now reside in
that module. The focused validators used their existing non-isolated invocation;
an isolated invocation lacked its Python dependencies and did not validate.

K16's implementation coverage is complete across the existing 624.40 s installed
file/directory and RO/RW/copy result, the 2,344.34 s live-authentication and private
work result, the shared invalid-source and Windows link tests, the 543.04 s
interrupted-publication result, and this native-preparation/private-Git result.
These checks cover distinct boundaries without repeating every case through
every entry point. Anonymous image lookup remains deferred with public image
delivery. T004's remaining default/native assertions and T008's complete frozen
candidate acceptance are still open.

At `48b91c0` with the native-terminal amendment, the default model journey passed
in **1524.39 s**:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::registered_model_work_preserves_thread_through_restart_and_idle_update -- --ignored --exact --nocapture --test-threads=1
```

Native Windows SSH used the saved alias and observed 120 columns by 30 rows,
then 112 by 27 after resizing the local console. The same remote shell reported
both exact sizes; SSH exited naturally with status zero, without forced cleanup.
The bounded adapter retained only its temporary compact result, which the test
removed. It adds no model turn, dependency, production code or persistent service.
The existing three independently tested edits, same-thread Pod replacement,
installed Python, exact claims, busy update staging and same-Pod idle activation
also passed through shared native preparation. Public retained/full removal and
saved-binding cleanup passed. Independent checks found the original three
schedulable nodes, four baseline namespaces and no PVs, node profiles, API
residue, native fixture processes or temporary terminal-result directories.
Test compilation, runtime all-target/all-feature Clippy with warnings denied,
PowerShell parsing, formatting, schema, traces and source review passed. This
closes the native-terminal resize assertion; remaining T004 assertions and the
complete frozen-candidate verdict remain open.

At `76ac250` with the lifecycle assertions, the same command passed again in
**1809.02 s**. After the first independently tested model edit, a public warm
launch preserved the physical boot, managed process generation and lifetime,
runtime/environment generation, upstream thread, single Pod and exact claims.
The existing installed Python also observed `EROFS` when sudo attempted to
create a new top-level root directory. After public stop, the original
StatefulSet remained at zero replicas with no environment Pod and the exact
claims preserved through a Controller restart and the configured 60-second
idle threshold plus one second. That interval used read-only observations.
The following public launch continued the same thread with the second tested
edit; busy update staging, idle activation, the third tested edit and native
terminal resizing also passed. No additional model turn or production code
was needed. Public retained/full removal passed; independent cleanup found
three schedulable original nodes, four baseline namespaces and no PVs, profiles,
API residue, native fixture processes or temporary terminal-result directories.
Test compilation passed in 38.15 s and all-target/all-feature Runtime Clippy
with warnings denied passed in 28.27 s. Formatting, schema, traces and independent
source review passed. Broader K11 and the other remaining T004 assertions are
still open.

The unused synthetic-filesystem preflight and its Runtime `tar` dev dependency
were removed: they did not test Spacesuit durable writes. Full environment,
Controller and Hub storage durability remain unproven. The separate native-client
attachment smoke was also removed; its assertions remain in K25's required
benchmark warm-up and sample series. The benchmark now has one direct test body,
and installation cases share one node-profile cleanup assertion.
The affected Runtime library run passed 109 tests with 20 live cases explicitly
ignored (`cargo test --locked -p spacesuit-runtime --lib --quiet`, 30.32 s).
Provider test compilation passed (`cargo check --locked -p
spacesuit-provider-kubernetes --tests`, 35.84 s). Formatting, schema, trace and
whitespace checks passed. Independent final cleanup confirmed the four original
namespaces, three schedulable nodes and no volumes, node profiles, installation
API residue or native fixture processes.

The combined Runtime/provider library compilation passed in 31.04 s after removing
one unused test import; both packages' all-target/all-feature Clippy passed in
37.30 s. Formatting, schema, trace and whitespace checks passed. This includes
the K16 fixture, K20 mechanism preflight and K28 explicit-subnet correction. The
Runtime test executable is `spacesuit_runtime-b2c30eec045a0f23.exe`, SHA-256
`20caaf0c83d865fe14517b0cb9317efa68359d491ef0b1343cd23a5917fd4440`;
the provider executable is `spacesuit_provider_kubernetes-ac8ebb725804d414.exe`,
SHA-256 `47915bce509d9a2d8f3519151d5686504cbbd5c7bc651b7cf938f4a32ba7bcaa`.
Production images and the native CLI remain unchanged. These checks establish no
new installed K16, full-storage mechanism or K28 verdict. The synthetic storage
preflight described by that compiled snapshot is no longer retained.

At `e48664d`, focused checks passed: six core admission tests, 87 Kubernetes unit
tests and 30 contract tests, 106 Runtime library and five Controller tests, and
172 CLI tests. The suites explicitly ignored 13 provider, 12 Runtime and four
CLI live cases. Four-package all-target/all-feature Clippy passed in 29.23 s;
formatting and whitespace checks passed. These results do not qualify the
previously built installed candidates against the new status behavior.

The native CLI was rebuilt from clean `c3e6637f43878ac00721ad3241f47557b48ae2e3`
in 55.34 s. Its executable SHA-256 is
`3ed0345f202f2efd0fa17fe77da2610c2118d46d985614ccf708c1caa49af7cb`.
The complete Controller Dockerfile also built successfully from that source:
`docker --context desktop-linux build --platform linux/amd64 --tag spacesuit-runtime-controller:wp026-admission-c3e6637 --file images/runtime-controller/Dockerfile .`.
Its index is `sha256:ff9e5ed8a52cad45b3be4a8ba8c1709a911fc2dd14ac8f088b0c15fb9617da06`
and amd64 manifest is
`sha256:beff2887bc60a4122cd72c04b8814ccc34289b8f7fb567b4159195de8c458387`.
Direct k3d import and exact digest verification/aliasing passed on all three nodes.
The existing engine, Hub and base pins are unchanged. Build and import success
do not establish installed status or resource qualification.

Full trusted specification validation passed at
`72c5bcba7649ecebf1002cf47eb0d95c08a010dc`: validator exit 0, 387,563 ms,
with the same pinned base and enforcement root recorded below. The first attempt
at `c3e6637` failed because the package's modified-artifact list omitted the
Controller-loss integration testcase. Adding that existing testcase ID fixed
the front-door check; workflow policy and the complete rerun then passed.

The next K25 invocation used that frozen native CLI, Controller and unchanged
engine/Hub/base pins:
`target/debug/deps/spacesuit_runtime-639f0590ce7b68a0.exe installation::live_tests::performance::cached_strong_launch_clients_and_resource_measurements --ignored --exact --nocapture`.
The test executable SHA-256 was
`610239c9b7f29c2bc7d91e48c68b5a3f9d0b885b0a0f33a995b167d4293b3adf`.
All 20 measured cached strong starts completed public launch and the independent
public-exec file check. Their p50/p95/max were 94,072.319/101,209.137/103,230.916 ms;
the advisory 15,000 ms p95 target was missed. Launch-ready receipts alone measured
49,153.744/53,127.054/56,410.052 ms. Public exec activates the registered project
again, so the complete file-proof boundary includes a second shared launch path.
Recorded phase scopes overlap or nest and their percentiles must not be summed
or subtracted to infer residual time.

The actual native-client warmup and 13 measured attachments passed exact-thread,
fresh-status and editable-composer checks, with graceful exit and no forced
cleanup. The next attachment exited before readiness. The adapter reported
`client-exited` at `attach`, with no configured thread or status card; that code
identifies the Spacesuit launcher exit, not its underlying cause. Its numeric
child exit status was not retained. This aborts the required client series:
no complete Codex/SSH/status distribution or idle/active CPU/RSS result is
claimed. First cached launch was 106,667.424 ms; PVC creation to observed Bound
was an upper-bound 3,712.453 ms, and the comparable bare-Pod readiness plus file
check was 1,915.556 ms for one sample. API round-trip maximum was 6.889 ms.
Public first pull, default-mode latency distribution and node/host overhead
remain unmeasured. Later source fixes were absent from this frozen candidate.
The invocation finished FAILED in 5,964.84 s. Its public uninstall completed;
independent cleanup found the four base namespaces, zero PersistentVolumes,
three fixture nodes without owned profiles, and zero fixture native processes.
The native installation/runtime and both project bindings were also absent.
The adapter now retains only the launched Spacesuit process's signed exit code,
elapsed time when natural exit is observed, and a finite classification of exact
known diagnostics from a final console read. Failed reads preserve the original
failure and cleanup; unknown text remains unclassified. Parsing and five direct
fixed/unknown/multiple-message classification checks passed without retaining
terminal text. The original failed attachment's cause remains unknown.

The current namespace-engine packet fixture passed in 166.21 s with engine index
`sha256:548ba08a1c812d25d69d15af0b5b2c339668df412617e8c84ccea1753bf275c9`,
executable `sha256:483f6d256c35699d1cbbf6712ae9eb108edfb87b83a83109cfb9283981342431`,
and base `sha256:0d915946e123aeb4c5be188f25ab7d5a5187564d6e71665530cea85d46007f1b`.
A native loopback origin established an allowed TCP stream and the Pod received
its first marker. After trusted rule deletion and observed drop-all, the same
accepted origin socket offered a second marker; the existing peer read had to
time out. Receiving a byte, EOF, refusal or missing exit status fails the case.
The unchanged fresh-connection denial and exact removal assertions also passed.
The first extended run passed its packet assertions but left generated node
profiles. Its owning fixture now waits for exact Pod/task absence, removes node
files through the supported helper and stops the engine before retiring namespaces.
The corrected run passed supported provider cleanup; independent checks found four
base namespaces, no PersistentVolumes and no owned profile on any of the three
nodes. This proves the held-stream cutoff, not Controller-owned normal stop or
useful Codex continuation under the fault. Provider all-target/all-feature Clippy
passed, and the preceding unit run passed 85 cases with 13 live cases ignored.

The owner-approved K25 amendment passed full trusted specification validation at
`228075061f0b1e50c65dc1ef91637a019dac2927`: validator exit 0, 425,814 ms,
with the same base and enforcement root recorded below. Actual Codex-client and
SSH-shell attachment are separate measured series. Latency targets are advisory;
required measurement, useful work, CPU/RSS bounds and security remain unchanged.

The K25 cell allocation was aligned before measurement on the same task-owned
k3d server and two agents. All three node cgroups share effective CPU set `0-7`
and retain a four-core quota each; their combined execution is bounded by eight
logical CPUs, without exclusive CPU reservation. RAM limits are 4 GiB for the
server and 6 GiB for each agent. The existing task-owned `meminfo` bindings were
corrected with those limits; after node restart, Kubernetes memory capacity and
allocatable values and each `/kubepods` memory limit match 4/6/6 GiB. Existing
worker Pods were verified as descendants with effective CPU set `0-7`.
Docker's combined RAM/swap limit remains 8 GiB per node, giving root swap
allowances of 4/2/2 GiB; sampled workload cgroups allow no swap. Kubernetes still
reports the shared host's 40 CPUs per node, which is not the enforced allocation
and must not be summed. API readiness, all node Ready conditions and identical
cached image/content inventories passed after restart. Container identities,
images and cluster ownership were preserved; no global Docker setting changed.
This preflight establishes the allocation, not a latency or resource-use result.

On 2026-10-12, `cargo fmt --all -- --check` and
`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
passed. `cargo test --locked --workspace --all-features --quiet` passed 1,310 tests;
39 separately invoked live tests were ignored. After adding the public setup and
retained-reinstall test, Runtime all-target/all-feature Clippy and
`cargo test --locked -p spacesuit-runtime --lib --quiet` passed again: 99 passed,
six live tests ignored. The new case is compiled, not live-qualified. Its command is
`cargo test --locked -p spacesuit-runtime --lib installation::live_tests::public_setup_reconciles_and_reinstalls_retained_state -- --ignored --exact --nocapture`.
It consumes four explicitly pinned public candidates through the CLI's existing
image settings and checks repeated setup, retained removal/reinstall, stable
namespace/claim/runtime identities and full public cleanup. At `fa4eace`, the
existing case additionally registers a synthetic project through the public CLI,
mutates and independently reads its workspace and selected read/write source,
and preserves their bytes and exact bindings through retained reinstall and a
fresh launch. It checks that reconciliation does not replace running compute,
reinstall does not launch compute, full removal retires the saved project, and
the original host source survives. The expanded case compiles; it still awaits
public images. No imported-image substitute is used in this case.

`python -B -m unittest discover -s release -p 'test_*.py'` passed all 19 checks.
The changed-file credential/personal-path pattern scan had no matches. Anonymous
manifest inspection refused the three existing default GHCR image references
and found no `spacesuit-network-engine:latest` manifest. Public setup remains
blocked on image delivery. The existing release publisher supports private,
unsigned delivery; it supplies neither public visibility nor image signatures.
Publication remains private under the owner's current direction. Public setup and
signed-artifact acceptance remain blocked; no registry or authentication workaround
is used to turn those missing assertions into passes.

Full trusted specification validation passed with implementation checkpoint
`832b848f168bbbb5a7fe48315b7efe01dd5fedd6` as head: validator exit 0,
397,995 ms, the same pinned base and enforcement root recorded below.
The existing [private candidate prechecks]([historical workflow run])
were started at `fb268f5727f700194299e551accb00b3d16deffe` with
`publish_image=false`, both platform/Windows checks enabled and
`codex_release=tags/rust-v0.157.0`. The run failed. Windows Rust checks, both
native collaboration payloads and assembly passed. Both native image jobs built
their artifacts and passed development-image and Hub scans, then failed the
Controller scan on three HIGH findings in Docker CLI's Go 1.26.8 runtime:
CVE-2026-78667, CVE-2026-78669 and CVE-2026-97031. The amd64 namespace-engine scan
passed; that image is not built in the arm64 job. The aggregate was skipped.
Unsigned Windows packaging exceeded its 25-minute job deadline while release
compilation was still progressing. Its job annotation confirms the timeout;
no package or install verdict was produced. The package job now allows 45 minutes
for its cold tool/build, archive verification and install/reinstall/uninstall checks.
Its checks, runner and artifact retention are unchanged.

The Controller Dockerfile now pins official Docker CLI 29.9.0, whose observed
client metadata reports Go 1.26.9 and commit `f415da8`. The matching source archive,
vendor notices and Go license were verified and pinned together. The
[upstream release notes](https://docs.docker.com/engine/release-notes/29/)
document the Go update. The complete local amd64 Controller build passed:

```powershell
docker build --platform linux/amd64 --tag spacesuit-runtime-controller:wp026-candidate-fixed --file images/runtime-controller/Dockerfile .
docker save --output $ScanArchive spacesuit-runtime-controller:wp026-candidate-fixed
docker run --rm --mount "type=bind,src=$ScanRoot,dst=/scan,readonly" --mount "type=bind,src=$ScanRoot/trivy-cache,dst=/root/.cache/trivy" aquasec/trivy@sha256:be1190afcb28352bfddc4ddeb71470835d16462af68d310f9f4bca710961a41e image --input /scan/controller-fixed-01a131d8-scan.tar --scanners vuln,secret --pkg-types os,library --severity HIGH,CRITICAL --ignore-unfixed=false --exit-code 1 --quiet
```

Here `ScanRoot` is the disposable `target/wp026-kubernetes` directory and
`ScanArchive` is its `controller-fixed-01a131d8-scan.tar` file. Image index
`sha256:3eac951c5ad7db39e4e7a5453952c0da197518c2f3106d734a0bfb1b5cd86565`
and amd64 manifest
`sha256:5ea490b7e64611efdd7ad113b04a4b7e702e84f657f06cbd570197703123eca7`
passed Trivy 0.70.0 with zero HIGH/CRITICAL findings and no reported secrets.
The archive was removed. A network-disabled, read-only, capability-free container
also reported `Docker version 29.9.0, build f415da8`.

The follow-up [private candidate precheck]([historical workflow run])
passed all nine jobs at `b37ca8b75cb13f33b87ac638f59e7c46787f3eed`, with
`publish_image=false` and the same pinned Codex release. Both native architectures
passed development, Hub and corrected Controller image builds, executable checks
and local image scans. AMD64 additionally passed the Rust dependency check and
namespace-engine build, notices and scan. Hosted Windows Rust checks and unsigned
package build, manifest verification and install/reinstall/uninstall passed.
Published-image assembly/scans were skipped. This precheck predates the strong
requirements-mount amendment below; it establishes neither signed delivery,
native Windows 10 qualification nor the complete G12 acceptance matrix.

## Strong-mode launch qualification

The [strong model journey](../../../../crates/spacesuit-runtime/src/installation/live_tests/model/strong.rs)
uses a prepared private registration, actual public launch/exec/Codex commands,
one tiny shell program with independent tests, and public uninstall. Its intended
assertions include non-root/zero-capability execution, running update deferral,
closed next-start activation and a second edit on the same upstream thread.
Its command is:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::strong::registered_strong_model_work_continues_after_next_start_update -- --ignored --exact --nocapture
```

The current private-pin run passed in 2,453.42 s, including installation, model
work, update/restarts and complete uninstall. Controller index
`sha256:27ff8337ce4d58377082494f4508fc0544c2e5a61bd25de9648ebe17a7e83c15`
used base `sha256:60555a5a90bb572fab685d76b4cb1abd776da6ee7c35ee5b9eb752edcc878d92`
and engine `sha256:548ba08a1c812d25d69d15af0b5b2c339668df412617e8c84ccea1753bf275c9`.
Both independently tested model edits used the same upstream thread. The exact
official 0.162.1 archive was deferred while running, then activated by the closed
supervisor on the next boot as UID 1000 with zero capabilities and no escalation.
First configured requirements, a changed value and removal applied only at their
respective restarts; configured files were root-owned and non-writable. Claims,
workspace changes and independent tests survived. These are functional results,
not startup-latency measurements.

Public uninstall removed runtime/project bindings. Independent checks found only
the four base namespaces, no PersistentVolumes, no owned seccomp profile on any
of the three nodes, and no selected-project SSH or Desktop setup declarations.
This qualifies the fixture's assertions. Modified-package refusal is recorded
separately below; other strong security cases, public delivery and complete
K23/K33/G12 remain separate.

Earlier failures below explain the corrections included in that passing run.

The first run failed before model execution because the API omits false Pod
`hostNetwork`, `hostPID` and `hostIPC` fields. Exact comparison now accepts those
documented false defaults while rejecting enabled host authority and missing
`hostUsers: false`. The regression failed before the fix and passes afterward.
Its cleanup exceeded the old 300-second harness bound; resuming the same public
uninstall completed. The full run took 418.63 seconds. Full uninstall now has a
600-second harness bound for its sequential graceful shutdown/reclamation stages;
other command and product deadlines are unchanged.

The second run passed object realization, then failed the policy EndpointSlice
read because installation RBAC omitted `list`. The workload role now grants that
one verb in its existing exclusive namespace. It grants no EndpointSlice mutation
or system/engine-namespace listing. The direct authority description and security
test intent passed trusted full validation before the role changed: validator
exit 0, 390,930 ms, head `cea1c1e47058aa9c83cf7e0376c17c78199eddce` plus the
local amendments, and the same base/enforcement root recorded below. The RBAC
regression also failed before the fix. Provider unit tests passed 82 cases with
12 external cases ignored; affected-crate all-target/all-feature Clippy passed.
The second live run took 483.78 seconds and completed public cleanup.

The third run passed actual Controller API listing in the workload namespace,
denied listing in the system/engine namespaces and denied EndpointSlice patch
authority. Public launch proceeded through admission, then failed at project-input
materialization. The shared publisher unconditionally invokes the root-owned
managed-requirements reconciler, including when commit attribution is unset;
Kubernetes realizes that call with sudo, which strong execution forbids. The
projection specification describes root publication after container start; this
Docker-oriented physical mechanism has no working realization inside the fixed
non-root Kubernetes container. Root-owned input itself is compatible with strong
mode. The earlier feasibility checks proved non-root model execution, network
enforcement and next-start update mechanics, but did not exercise this production
input-reconciliation path. Their results remain valid. The owner approved read-only
publication through the existing bootstrap ConfigMap. The bounded amendment passed
trusted full validation before implementation: validator exit 0, 414,640 ms,
head `b37ca8b75cb13f33b87ac638f59e7c46787f3eed` with its local canonical amendments,
and the same base/enforcement root recorded below. No privilege expansion is used.

That run took 504.81 seconds, completed public uninstall and removed native
runtime/project bindings. Independent reads afterward found only the four initial
namespaces, no PersistentVolumes and no owned profile on any of the three nodes.
The second and third runs used Controller
`sha256:3bd1d9642ddf510d6a65f178d7820460d947fb19f84e3b81aa4d45e670f36617`,
base `sha256:60555a5a90bb572fab685d76b4cb1abd776da6ee7c35ee5b9eb752edcc878d92`
and engine `sha256:548ba08a1c812d25d69d15af0b5b2c339668df412617e8c84ccea1753bf275c9`.
The third fixture installer included the corrected RBAC. These runs establish
neither strong model work nor update activation; K23/K33 remain unqualified.

The approved implementation publishes the existing prepared requirements TOML in
the immutable bootstrap ConfigMap, mounts that exact file read-only and verifies
its owner, protection and digest before opening Codex. First configured use checks
the original image path through the existing seed step, including on retained
storage. Stopped reconfiguration rotates only the recorded owned ConfigMap and
recovers interrupted deletion, template update and creation without accepting a
foreign UID. No process, store, dependency or root capability was added.

Provider unit tests passed 85 cases with 13 external cases ignored; Runtime unit
tests passed 99 with seven external cases ignored. The three Docker seed cases
passed in 14.77 s, covering image collisions, interrupted preparation and preserved
data. Runtime/provider all-target/all-feature Clippy passed in 27.89 s; formatting,
diff checks and the native CLI build passed. Postimplementation trusted validation
also passed: validator exit 0, 410,369 ms, the same base/enforcement root and
`b37ca8b75cb13f33b87ac638f59e7c46787f3eed` plus these local amendments.

The complete Controller build produced index
`sha256:ca7b07dc7e6cf05b1c0e7abe7dc27b24992ce1bce20ec540d0a2dc84241e7db4`
and amd64 manifest
`sha256:c322ccb6e6610ccf43d239bd8dfee98be83e78c8a0ddc928e3a47d40c3c97b5b`.
The index was imported and verified on all three nodes, with the same base and
engine pins as the preceding run. The live journey failed in 1,471.94 s. It passed
its first actual model edit and independent tests, plus UID 1000, zero capabilities
and no escalation. First configured use on retained storage also passed: the
mounted file was UID 0, GID 1000, mode 0444 and non-writable, with unchanged claims
and earlier model work. The exact official 0.162.1 archive was staged and reported
Deferred while the running process and release stayed unchanged. Its next restart
failed the policy configuration/listener/Pod-binding check. The generic diagnostic
does not yet distinguish policy-process startup from EndpointSlice publication.
Update activation, same-thread continuation and subsequent requirements change
and removal were not reached. Public uninstall completed, removed native runtime
and project bindings, and left only the four initial namespaces and no
PersistentVolumes. Independent checks found the owned node profile absent on all
three nodes. Generated SSH/setup declarations were left behind, exposing
the separate native cleanup defect under repair. K23/K33 and G12 remain unqualified.

Two subsequent runs used the imported Controller index
`sha256:c73f0f3fc4917df2023c00bb700b80c71aea0b40664ab954f0977bac2c23eb33`,
which distinguishes policy startup and endpoint-admission failures. Both failed
before their first model assertion: one in 554.08 s with unidentified native-store
lock contention, the next in 649.51 s during initial launch's SSH readiness check.
Source review found no nested environment-set acquisition on registered launch
or exec. Static diagnostics now distinguish lock scope, the public command verb
and typed SSH verification outcomes without exposing command arguments or raw SSH
output. Locking, deadlines and readiness success conditions remain unchanged.
Neither attempt adds strong-mode qualification. Both removed cluster resources;
independent checks found only the four initial namespaces, no PersistentVolumes
and no owned node profiles on all three nodes. The second left two generated SSH
files, exposing the partial-publication ownership gap described below.

A further run with that Controller passed the first model edit, retained
requirements mount and deferred package staging, then failed in 1,521.88 s at
`policy control Inspect command failed`. This precedes EndpointSlice validation.
The new policy container was Running but not ready; its EndpointSlice already
named the correct new Pod. Public uninstall completed, and independent checks
found no owned namespaces, volumes, node profiles or selected-project SSH files.
Source inspection identified a startup gap: container Running can precede local
control-socket publication. The original operating-system error was not retained,
so that run alone does not prove the exact connection failure.

Inspection now waits at most the existing three-second bound for an absent or
refused local socket, before sending any request. Activation, other connection
errors and failures after connection are never retried. Exact absent/refused
errors have fixed diagnostics; raw stderr remains private. All four Linux tests
passed with `cargo test --locked --release --package spacesuit-provider-kubernetes
--lib network::policy::process::tests -- --nocapture`: delayed socket publication,
bounded absence/refusal, immediate permanent/no-wait errors and no replay after
disconnection or malformed output. Native provider units passed 85 cases with
13 live tests ignored, and provider/Runtime/CLI all-target/all-feature Clippy
passed. The passing installed continuation run above includes this correction.

The separate modified-package fixture passed in 876.70 s, including public
uninstall, with the same Controller and engine pins above and rebuilt base index
`sha256:0d915946e123aeb4c5be188f25ab7d5a5187564d6e71665530cea85d46007f1b`
(amd64 manifest `sha256:70776f98c4d3ba612e8e06e7e2c2212d615fa837da315982da3b184ac3e01c8b`).
The full shared-base build preserved the canonical pipeline and notices; its
protected supervisor adds a fixed activation-refusal diagnostic. The command was:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::strong_tamper::registered_strong_corrupted_package_is_refused_before_opening -- --ignored --exact --nocapture
```

The fixture bound the exact Pod, environment claim and runtime-owned node storage
before reading the active package's symlink and hashes with node tools. Initial
admission passed. After admitted UID 1000 modified the verified staged 0.162.1
archive, the replacement boot emitted the activation-specific refusal and stayed
closed, with no app-server child and no container restart. Active package hashes,
the corrupted archive and exact claims remained unchanged. Public uninstall
removed runtime/project bindings. Independent checks found only the four base
namespaces, no PersistentVolumes or owned node profiles, and no selected-project
native SSH or Desktop setup declarations. Native all-target/all-feature Clippy
also passed. Successful update activation on this rebuilt base remains separate
from the earlier positive journey's base pin; no complete candidate verdict is
claimed.

## Native client cleanup

Full runtime removal now retires this machine's exact-owned Kubernetes SSH and
Desktop setup declarations before forgetting the installation/project bindings.
The saved runtime, all namespace identities, selector and filename must match;
foreign/manual declarations and reusable keys are preserved. A native cleanup
failure leaves the saved removal stage and original preview available for retry.
Retained removal preserves the declarations. Native publication and delayed
pairing metadata updates now share the existing removal lock and recheck the
original ready installation, preventing an in-flight launch from republishing
connections after removal.

A later K25 smoke exposed an immediate native lock refusal after the Controller
launch completed. Kubernetes publication now uses the existing foreground wait
(at most 45 s), then performs the same ready-installation and identity checks
under the acquired lock. The competing process was not identified. The focused
regression passed both brief contention followed by successful publication and
removal completed while publication waits; the latter still refuses publication
and preserves the existing native files. The 12 foundation tests also passed,
including bounded lock failure. The CLI rebuilt successfully. No launch or API
retry was added; real-client qualification remains separate.

Focused SSH tests passed 14 cases with one external test ignored, including
ownership, replacement, lock exclusion and incomplete/replaced/forgotten runtime
checks. The eight Desktop declaration tests passed. Provider units passed 85
cases, Runtime units passed 99, and CLI/provider/Runtime all-target/all-feature
Clippy passed in 32.02 s. The expanded public-removal fixture compiles and awaits
live qualification. The first subsequent failed strong fixture completed public
removal with no selected-project SSH files. The later SSH-verification failure
showed that file publication preceded ownership recording. Kubernetes now writes
the exact reconnect and cleanup identity into the initial wrapper before verifying
SSH. The wrapper also precedes its endpoint: a refused wrapper replacement leaves
the prior endpoint unchanged, as verified with a Windows reader holding the file.
The regression exercises real file publication, failed verification and exact
cleanup while preserving keys and unrelated state; all 15 focused SSH tests pass
with one external test ignored. The two incomplete task-created files were moved
to recovery storage after exact selector, timestamp, path and content checks.
Three earlier stale test setup declarations and six SSH include files
were separately retired with recovery copies after exact ownership and namespace
absence checks. Cached entries previously imported into Desktop may still require
its supported Connections removal action; removing setup declarations does not
claim deletion of app-internal cache entries.

## Managed requirements and startup ordering

The owner requires fast startup, shared Docker/Kubernetes images and complete
strong-mode containment. Docker's idle entrypoint already publishes requirements
before explicitly starting Codex. Kubernetes's entrypoint starts the app-server
after admission while shared input publication follows. Both entrypoints are in
the same maintained image; a separate image family is unnecessary.

Inspection of the pinned upstream [0.157.0 session construction](https://github.com/openai/codex/blob/rust-v0.157.0/codex-rs/core/src/session/session.rs#L1560)
and [0.162.1 session construction](https://github.com/openai/codex/blob/rust-v0.162.1/codex-rs/core/src/session/session.rs#L1611)
shows that new and cold-resumed sessions load fresh requirements and construct
hooks from that configuration. Warm-resumed sessions retain their prior snapshot;
ordinary turn start is not a general hook-policy reload.

A bounded upstream probe on the existing shared base image
`sha256:60555a5a90bb572fab685d76b4cb1abd776da6ee7c35ee5b9eb752edcc878d92`
confirmed the first-session behavior with Codex 0.157.0. The app-server completed
initialization with requirements absent and zero threads. The fixture then published
a root-owned managed hook and created the first thread without an intervening
configuration/list request. One real model turn produced an actual blocked
PreToolUse event: the hook marker existed and the requested shell sentinel did not.
The turn completed. The 10,692-ms probe included container creation, the model turn
and cleanup; it is not a Kubernetes startup benchmark. Its one read-only-root,
capability-free disposable container, tmpfs credentials and temporary script were
removed and absence was checked. No transcript was retained.

The proposed extra startup phase was withdrawn. On 2026-10-12 the owner approved
the wording correction: default Kubernetes may overlap app-server startup after
admission with managed-input publication, which must complete before supported
clients can access the new boot. Code review found that the Controller serializes
new-boot connection requests behind publication, launch progress exposes no
connection, and saved native/Radio routes bind the prior boot. New SSH keys and Hub
readiness are published after input materialization. Existing same-boot, same-policy
work may continue during a recheck. Docker retains publication before Codex process
startup; strong Kubernetes retains its protected mount and verification before
opening. No latency or complete containment verdict is established by this
investigation.

Full trusted validation, including the approved wording and work-package delta,
passed at `1950edc1566096d9cc911a6ac8800dfa8429e021`, exit 0 in 403,097 ms,
with the same base and enforcement root recorded above. The operation-store
suite also passed all 39 cases after the scoped lock diagnostic change.
This is contract validation, not a G12 verdict.

## Current implementation work

The native command paths now resolve registered Kubernetes projects, including
selection from a second machine. Radio administration and selected-installation
removal use the shared Controller; stopped services start for mutating requests.
SSH reconnect can authenticate the previously admitted exact boot from its existing
protected client registration while the Controller or engine is unavailable.
Provider failures retain authored reason and phase through the shared launch
diagnostic. Image pull, filesystem preparation and policy/supervisor startup
failures have distinct bounded reasons; raw Kubernetes messages are excluded.
Claim-provisioning diagnosis includes the environment, workspace and Codex-home
claims selected by the exact workload template. Captured environment variables
reach the primary workload, remain absent from the privileged seed step, and
bind launch intent through their captured value digests.

Connected registered launch exposed missing local Git initialization and an
IP-only shared readiness check. Creation now initializes the local repository
on `main`; shared readiness accepts the existing canonical DNS form while each
provider retains its endpoint authority checks. Installed observation confirmed
the local branch and absence of a remote, and the Controller recorded creation.
The owner administration client also needed the deployed provider's request and
response types: decoding a nonempty Kubernetes reply as Docker had broken native
launch and inventory. Its existing deployment argument now selects those types.
Native control retains its private Unix socket when Hub TLS is enabled. The
installed upgrade check below verifies both native control and nonempty inventory;
complete public launch and execution acceptance remains open.

Public registered launch and execution now pass against a Controller-owned
environment. Launch reported readiness with unchanged environment/app-server
generations; exec verified the local branch and no remote, wrote and read a workspace
marker, and proved that neither the runtime user nor sudo could write the projected
SSH keys. A separate unregistered-key attempt was refused by public-key authentication.
The native proxy flushes binary chunks, and its verifier preserves the configured
proxy: a command-line `ProxyJump=none` had suppressed that command. Kubernetes uses
the read-only key mount's protection because its projected directory mode is not
usable for OpenSSH's ordinary mode check. The adapter also publishes Codex's
standard control-socket alias to the exact observed listener, as Docker does.
The launch and exec samples took 28.10 s and 19.33 s; they establish no p95 latency
claim. Setup and registration still used synthetic prepared inputs and imported
images, with no model task; complete public setup and useful-work acceptance remain open.

Remote Git acquisition now shares Docker's ref parsing, exact-commit verification,
checkout sequence and explicit credential selection. Kubernetes supplies admitted
Pod execution and records the resolved `WorkspacePlan` in the existing Controller
progress before checkout. Acquisition and publication have separate progress;
recovery keeps the pinned commit, and a ready checkout bypasses acquisition.
Changed acquisition settings keep the retained workspace ID and ownership nonce;
the new template applies only to a subsequent acquisition. The identity correction
also binds a newly resolved plan to the existing environment's workspace ID.
An additional mount of the same workspace data permits publication beneath selected
input mounts without writing to their sources. Staging stays on that disk and
publishes Git metadata last. The helper uses existing Bash, jq, Git and coreutils;
it adds no package, resident process, claim or store.

Focused verification passed 12 shared workspace tests, 137 Docker provider tests
(one unrelated live test ignored), and 81 Kubernetes provider tests (twelve live
tests ignored). Copied and mounted inputs that directly overlap the provider's
control directory are refused before cluster mutation. HTTPS credentials preserve
DNS case semantics and bind the configured port. A Git URL-matching check selected
the header only for the specified port. The changed-source regression compiles a
new configuration and verifies retained claim receipts, workspace progress and
successor lineage without Git execution. The shared workspace and Docker suites
passed in 0.42 s and 5.45 s; the complete provider unit run also passed after the
update-refusal correction. Its 29 provider contract tests passed in 0.72 s.
Clippy passed in 29.63 s:

```powershell
cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker -p spacesuit-provider-kubernetes --all-targets -- -D warnings
cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::workspace::tests::workspace_publication_recovers_interrupted_moves_and_preserves_completed_work -- --ignored --exact --nocapture
```

The filesystem test passed in 1.03 s: interrupted file and Git-metadata moves
recovered, completed dirty/untracked work survived replay, and foreign ownership
and symlink canaries were preserved. Its automatically removed, network-disabled
container used image `sha256:b04cf4336482f3936f9c18c9af1071d5f69e18f960083eee990dc3bea9ec7600`
and 64 MiB tmpfs; Python was confined to that test harness.

The disk/Codex connected provider sequence passed in 794.93 s, including the
remote-workspace check before it was separated into its own focused case:

```powershell
cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::environment_seeds_once_admits_and_preserves_disk_across_retained_restart -- --ignored --exact --nocapture
```

It captured only the declared synthetic SSH context, acquired the advertised
default through real Git and authenticated Pod exec, and recorded the exact plan
before checkout. An injected lost reply after the publish checkpoint was recovered
after advancing the remote branch; the published workspace kept the original
commit. A subsequent local commit plus dirty and untracked files survived stop and
Pod replacement with the synthetic remote absent. The existing Codex drain/SSH,
image replacement and both storage-transfer checks also passed. Namespace,
volume, storage-class and native test-key cleanup were independently confirmed.
The run used the existing environment/engine pins and successor image below,
with the current native provider and direct fixture arrangement. It does not yet
qualify registered remote acquisition through an installed Controller or complete
K04/G12.

The separated remote-workspace test passed in 360.92 s with a changed repository
setting before restart:

```powershell
cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::workspace::ssh_workspace_recovers_and_keeps_work_after_source_change -- --ignored --exact --nocapture
```

The new configuration produced a different creation-template ID. The replacement
Pod preserved the original workspace ID, immutable creation plan, local commit,
dirty files and untracked files while the synthetic remote was absent. Namespace,
volume, storage-class and native key-file cleanup were confirmed. This run uses
the current native provider and the same imported environment/engine pins.

The Controller image was rebuilt with the workspace implementation and identity
correction using the runtime-stage build command below; release compilation took
235.8 s. Imported index
`sha256:e8f94c1eac0f2910033b20a2a300c178ed4544270dde4123e310b15e02235991`
was verified on all three nodes. This local qualification image includes the Rust
and Docker notices; it does not establish final OS-notice or release-distribution
qualification.

The installed Controller then passed registered remote acquisition through public
`launch --registered-project` and `exec --registered-project`. The removal sequence
passed in 564.41 s:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall -- --ignored --exact --nocapture
```

Registration used the ordinary owner administration request with synthetic
prepared inputs, captured through the shared projection pipeline. Public execution
checked the advertised branch, exact remote and commit, repository file, and
protected SSH-key mount. It wrote a workspace marker and read it again after the
synthetic Git server was removed. Dry-run, retained removal, interrupted uninstall
and original-operation cleanup all passed, including exact four-claim retention
and removal of namespaces, storage, node profiles and native selections. Runtime
Clippy passed after the test changes in 30.25 s.

The temporary Git fixture used the existing tool image
`sha256:b04cf4336482f3936f9c18c9af1071d5f69e18f960083eee990dc3bea9ec7600`,
a read-only root, UID 1000, zero capabilities, 32 MiB tmpfs and one ephemeral
loopback port through Docker Desktop's host gateway. That external route avoids
the protected node subnet. Its exact container removal and native key cleanup were
confirmed. No user Git credential or host checkout was captured. Public
`project register`, anonymous image availability, real model work and complete
K04/K16/K27 acceptance remain unqualified.

The live-input provider test passed in 624.40 s:

```powershell
cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::inputs::live_inputs_share_only_selected_objects_and_refresh_files_in_place -- --ignored --exact --nocapture
```

The shared capture and automatic binding selected one file, aliased by an RO and
an RW mount, plus one directory; an optional missing source was omitted. The
installed Controller image's transient helper seeded exactly those two objects
and was removed before environment creation. Two environments ran on different
nodes and saw the same file inode. User and sudo writes through the RO mount
failed; RW writes and directory-child replacement reached the peer. Copied files,
workspace markers and environment claims stayed independent, and native source
files and an unselected sibling stayed unchanged.

Seeding an existing source did not upload changed host bytes. Explicit refresh
updated both live views without changing the file inode. A stopped environment
restarted in a new Pod with the same disk, private work and cluster-source bytes
despite stale host files. All helpers, namespaces, volumes, generated storage
configuration and native fixture files were removed. Provider Clippy passed in
20.94 s. This uses direct provider arrangement with the imported pins above;
public registration, actual Codex authentication renewal, interrupted source
publication and all K16 source-boundary cases remain open.

Codex activation refusals now use the shared failed-effect contract with no
mutation receipts. The former successful envelope made the shared updater treat
normal deferral as uncertain failure. A strong-mode request reproduced that bug;
the corrected request returns a valid refusal without a Kubernetes write:

```powershell
cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects::storage_tests::strong_runtime_activation_returns_a_definitive_refusal_without_mutation -- --exact --nocapture
```

The regression passed in 0.61 s and provider Clippy passed in 6.68 s. A subsequent
runtime-stage Controller build included this correction (224.6 s release
compilation), producing imported index
`sha256:29869b19ec45e09c255c63dc26a72a54ceb3755eeb3afd9f9e0b33234d2a6339`,
verified on all three nodes. Full default/strong update and thread-continuation
acceptance remains open.

The physical default-update test passed in 338.21 s:

```powershell
cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::packages::default_codex_update_stages_while_running_and_activates_in_the_same_pod -- --ignored --exact --nocapture
```

The base image supplied Codex 0.157.0. The test used the official Linux amd64
0.162.1 package (162,905,879 bytes), verified against its published digest
`sha256:a676f5722aae0d86cbe3764332f08eab1fdd89dc0a300b3ad4ffbf48611fa3e3`.
A running Codex process refused activation, invalid archive bytes were rejected,
and the valid package staged without changing that process. After the ordinary
drain/stop sequence, publication and a new app-server process succeeded inside
the same Pod and compute instance. A standalone executable installed with sudo
was run before and after; it and workspace/Codex-home markers survived. The old
process lifetime was rejected, and completed publication replay kept the new one.
Exact namespace/storage cleanup was confirmed. No model task, upstream thread,
Controller idle scheduling or strong-mode activation is qualified by this test.

Real model work through registered public `exec` passed in 927.91 s:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::registered_model_work_preserves_the_upstream_thread_after_retained_restart -- --ignored --exact --nocapture
```

This used the newer Controller index above, no Hub, and one explicitly selected
copied Codex authentication file through the shared capture/registration pipeline.
The test installed Python with public sudo execution, created a tiny synthetic
repository inside the managed workspace and independently observed its failing
test. The official CLI, invoked through registered `exec` with an explicit
workspace sandbox and noninteractive approval selection, fixed the function.
Independent tests passed and the original test file stayed unchanged.

Public stop/start replaced the Pod while preserving exact claims, installed Python
and the edit. Resuming the actual upstream thread produced a second distinct edit;
independent checks verified the added behavior and unchanged original tests. Public
retained/full runtime removal completed, retired saved runtime/project state and
removed the copied authentication state. Namespace, volume, storage-class and all
three node-profile removals were independently confirmed. No model text, credential
value or raw transcript was retained.

The run used a 4 MiB outer output bound. The fixture also sets the public exec
capture bounds to 4 MiB and its inner timeout to 240 s. Those explicit arguments
postdate this run; the extended attempts below exercised them successfully for
both CLI edits. Runtime Clippy passed after that initial test change in 24.53 s.
Public project registration and image delivery were
still arranged with imported images and prepared inputs. This result does not
qualify `spacesuit codex`, managed app-server/GUI continuation, live authentication
renewal, or model-thread continuation across a package update.

The model fixture now extends through Controller-owned idle activation and a
third edit through the managed app-server:

```powershell
cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::registered_model_work_preserves_thread_through_restart_and_idle_update -- --ignored --exact --nocapture
```

The first extended attempt failed in 948.78 s on a malformed test request before
staging. The exact 0.157.0 binary's generated schema confirmed that
`thread/resume` takes a `sandbox` string; that attempt selected `workspace-write`.
The fixture was corrected.
Temporary schema output and its read-only image mount were removed.

The corrected attempt used Controller index
`sha256:317fccf54e14fe66d7f5650c15d0097801c0e4eb7d7fc2067a8fbc8890856b6f`
and the same 0.157.0 base. Both independent CLI edits and retained restart passed.
The managed app-server resumed the actual thread. A bounded user-shell turn kept
it busy while the Controller downloaded and staged the verified 0.162.1 package;
the serving process and package stayed unchanged. After that work ended,
activity observation repeatedly reset and activation did not complete within
the 300 s bound. The whole test failed in 1318.63 s. Public retained/full removal
completed and independent reads confirmed no remaining task namespaces or volumes.
This is failed Controller-update qualification, not a same-thread update PASS.

A shared status correction now reports manual idle progress and a pending update
notice even when automatic scheduling is disabled. Its regression failed before
the correction and passes afterward. All 99 runtime unit tests passed (five
external fixtures ignored), most recently in 29.47 s; runtime Clippy and the
native CLI build passed in 28.65 s and 43.05 s. The activity diagnostic now keeps
static provider reasons and distinguishes thread, background-command and
transport failures without exposing upstream content.

One replay added graceful WebSocket closure and a bounded proxy-exit wait to avoid
invalidating the global process scan. That replay still failed to activate. The
workaround has since been removed with that scan under the owner's correction below.
The supervisor also now sends the required
non-escalating HUP. All nine Linux supervisor unit tests passed, including an owned
child whose distinct HUP/TERM outcomes verify repeated non-escalating stop requests
(1.90 s for the eight binary tests). The separate protected-boot integration test
was ignored by that unit command. It ran in a disposable, network-disabled container:

```powershell
docker --context desktop-linux build --target helper-builder --file images/base/Dockerfile --tag spacesuit-wp026-supervisor-tests .
docker --context desktop-linux run --rm --network none --entrypoint cargo spacesuit-wp026-supervisor-tests test --locked --offline -p spacesuit-admission-supervisor
```

The rebuilt 0.157.0 base runtime index is
`sha256:2d319f4331e445d9131ef044f352c8673bb59dfadc38e86297d0a7e9ae031d01`.
It includes the HUP change and reviewed upstream notices; final OS/distribution
qualification remains separate. The Controller rebuilt successfully (223.8 s
release compilation, 3.4 s export), with index
`sha256:196aa8be94918605aa37d1bb9dd86cee9dfd773f06ce69cd1f545bc77cb8644c`.
Both images and the 4 MiB managed-client frame/message limit were exercised in
the third replay. Both CLI edits, retained restart and busy-thread staging passed;
the Controller again failed to activate within 300 s. It reported an intermittent
admitted-boot/process mismatch, while a separate protected inspection observed
an open, complete boot with the original process. The whole test failed in
1444.52 s. Public retained/full removal completed; independent reads confirmed
only the four built-in namespaces, no persistent volumes and no task profile on
any of the three nodes. Graceful proxy closure alone has not resolved this failure.
No G12 or complete K23 result is claimed.

The owner's October 12 correction preserves forced Codex approval/sandbox bypass
and uses the container as the isolation boundary. Setup no longer requires the
nested Codex sandbox canary; its user-namespace, node-profile, capability, storage
and network checks remain. The model fixture now uses public `spacesuit codex`
with stdin and bounded JSONL output, and requests the same bypass policy for
managed continuation. Both independent edits, the retained thread and installed
tools and post-update continuation passed in the corrected PID-only run below;
the earlier sandboxed results are separate compatibility evidence.

The owner also removed the all-process prerequisite. The protected supervisor now
observes only its recorded app-server PID, start time and executable identity;
confirmed child exit supplies absence. The schema permits zero or one managed
process. Unrelated processes and listeners are not inspected. The shared thread
and background-command activity checks remain. The regression with an unreadable
unrelated executable failed on the former scanner and passes on the corrected
implementation. All nine Linux supervisor unit tests, the targeted provider and
runtime suites, native CLI build, formatting and Clippy passed. Trusted full
validation of the direct contract amendment passed in 379,690 ms.

The live replay uses Controller index
`sha256:bf394a020aa36037e145d266a5b4d701e4314b7bca5c0aedcb716ebd8c366f16`
and base fixture index
`sha256:2537d70dfb72ccccca182497fe43c9fb70e0dfae6f25e79e0849c462dab563ac`.
The latter replaces only both static supervisor locations in the existing 0.157.0
fixture with the current locked build; their SHA-256 is
`f675bd90a6dcf06ce07d846b85d73232c67bd84d738452fcfd8480f1ccfffd79`.
The Controller uses the complete Dockerfile build. Both pins were imported and
verified on all three nodes. The run failed in 931.82 s after both public headless
edits, retained restart, busy-thread staging and idle activation passed. The
updated process, same Pod, exact claims and staged-package inode checks passed;
the first subsequent public exec failed during launch preparation.

Protected inspection confirmed a complete, open boot with the new app-server PID
and package. The shared update completion had retained the old provider resource
snapshot, so the next launch compared the new process with the old package digest.
Completion now refreshes that snapshot after restoring readiness and saves both
together. Six focused idle/recovery tests passed in 27.83 s; all 99 runtime unit
tests passed in 36.04 s, with Clippy and formatting also passing. Failed model runs
now proceed directly to full public cleanup and preserve the original failure;
successful runs still check retention.

The corrected replay passed in **1438.18 s**, using the same base and engine with
Controller index
`sha256:690099f3623f248e6d56525f1685872d4eeb014a8e4a8dfe6f34a5288d945810`.
Both public headless edits passed independent tests on the same upstream thread
across Pod replacement. The Controller staged 0.162.1 while that managed thread
was busy, then activated it at observed idle without replacing the Pod or claims.
The verified staged package retained its inode and modification time. Public exec
continued successfully, installed Python and workspace tests remained usable, one
completion notice was retained, and the same managed thread made a third edit
that passed independent tests. Public retained and complete removal passed; the
test verified removal of saved runtime/project bindings. Independent checks found
only the four original namespaces, zero persistent volumes and no owned profile
on any of the three nodes. No raw model output or copied authentication remains
in the fixture. This qualifies the stated default-mode update and continuation;
strong-mode updates, public image delivery, real-client qualification and G12
remain open.

A fresh base-image build exposed two separate packaging issues. The Dockerfile's
embedded shell requires LF line endings; `.gitattributes` now enforces them for
both the base and Hub Dockerfiles. The build then refused 63 installed package
entries absent from the reviewed OS notice inventory. The catalog now records
the reviewed package recipes/source revisions and the additional libuv authors;
the installed GitHub CLI is pinned to the version covered by its reviewed notices.
The complete base build passed with
`docker build --platform linux/amd64 --build-arg CODEX_RELEASE=tags/rust-v0.157.0 --tag spacesuit-base:wp026-candidate --file images/base/Dockerfile .`:
index `sha256:8497b884888af9c61504a3f060705bb1b4afdd93685e78b084167b114cd0fb0d`.
The executable/notice smoke check passed. Both supervisor copies have the same
`f675bd90a6dcf06ce07d846b85d73232c67bd84d738452fcfd8480f1ccfffd79` SHA-256 as
the supervisor in the passing live update fixture. Public or signed artifact
delivery remains unqualified.

That base candidate failed Trivy on HIGH-severity `CVE-2026-78669` in
`gh 2.101.0-r0`; the supplier's fixed version is `2.102.0-r2`. The corrected
Dockerfile selects that fixed package. Its amd64 and arm64 supplier SBOMs contain
the same 164 third-party modules. The catalog supplements the official 2.102.0
notice report with 62 original notice files from the 44 missing module versions
and verifies the unchanged Go 1.27.2 license. Upstream notice assembly now depends
only on the attribution tools and reviewed upstream inputs, so changes to
Spacesuit code do not invalidate that stage. The corrected full build passed:
`docker build --platform linux/amd64 --build-arg CODEX_RELEASE=tags/rust-v0.157.0 --tag spacesuit-base:wp026-candidate-fixed --file images/base/Dockerfile .`.
Its index is
`sha256:60555a5a90bb572fab685d76b4cb1abd776da6ee7c35ee5b9eb752edcc878d92`.
The notice/executable smoke check passed, including the unchanged qualified
supervisor hash. The pinned Trivy image scan returned 0 with no HIGH/CRITICAL
vulnerabilities or secret findings. The rejected image tag and both temporary
base-image scan archives were removed. This is local artifact evidence, not
signature or public-delivery qualification.

The complete Hub build, `docker build --platform linux/amd64 --tag spacesuit-radio-hub:wp026-candidate --file images/radio-hub/Dockerfile .`, passed with index
`sha256:721ed3c43213f83b1be47078f22ca8a86119e6f1ee67725ba7cabdc08e130a4f`.
Its executable/notice smoke check and the same pinned Trivy 0.70.0 image scan
described below passed: no HIGH/CRITICAL vulnerabilities or secret findings.
The temporary scan archive was removed; only the ordinary scanner cache remains.

An earlier installed Controller image change preserved the environment Pod and
all four claim/volume identities, and public inventory decoded the registered
environment. A subsequent public `exec`, which ensures launch, failed because
retained workspace reconciliation incorrectly applied the new-creation check
against the entire current deployment. Reconciliation now shares the existing
retained-effect check: the original environment plan, all namespace identities,
RuntimeId and qualification stay bound across compatible system-image changes.
New creation still requires the complete current deployment binding; source and
configuration checks remain independent.

The focused API-backed upgrade regression passed in 0.88 s. Retained object intent
is unchanged across upgrade and rollback, stale creation is refused, and changed
runtime, namespace, qualification, configuration or source identities fail without
API writes. The former inventory-only live fixture is replaced by a self-contained
[Controller upgrade journey](../../../../crates/spacesuit-runtime/src/installation/live_tests/model/system_upgrade.rs)
that requires public exec and three independently verified edits on one upstream
thread across upgrade and compatible rollback. It also observes the actual managed
PID/start time, Pod, runtime and claim identities, and always performs public
uninstall. The journey passed in 964.63 s with Controller index
`sha256:ca7b07dc7e6cf05b1c0e7abe7dc27b24992ce1bce20ec540d0a2dc84241e7db4`
upgraded to `sha256:27ff8337ce4d58377082494f4508fc0544c2e5a61bd25de9648ebe17a7e83c15`
and rolled back to the original index. It used base
`sha256:0d915946e123aeb4c5be188f25ab7d5a5187564d6e71665530cea85d46007f1b`
and engine `sha256:548ba08a1c812d25d69d15af0b5b2c339668df412617e8c84ccea1753bf275c9`.
All three model edits passed independent tests on the same upstream thread;
each transition preserved the healthy Pod/container, managed PID/start time,
runtime, generation, claims and saved registration. Public uninstall passed.
Independent checks found four base namespaces, no PersistentVolumes, no owned
seccomp profile on any node and no selected-project native SSH/Desktop setup
declarations. Signed/public delivery, Hub upgrade, incompatible-state refusal
and the complete K24 verdict remain unqualified.

Explicit workspace and Codex-home volume selections now create separate PVCs,
mount their data and seed them through the existing first-boot init step. Retained
claim UIDs and receipts stay pinned until the shared Controller's exact confirmed
removal preview authorizes replacement. SSH host keys follow Codex-home storage.
Unit checks cover all four storage combinations, independent removal, missing
claims and UID replacement. Two transient, network-disabled containers exercised
the actual seed script against the pinned base image below: repeated seeding
preserved workspace and Codex sentinels, the SSH key and its UID/mode in both
environment-disk and separate-volume layouts (8.98 s; tmpfs only, automatic removal).
That earlier check did not qualify Kubernetes volume attachment or filesystem
replacement.

Storage-layout changes now reuse the offline seed and original environment disk.
The seed parks embedded data while copying it to a newly selected volume, or reads
an old volume through a temporary read-only mount before restoring it onto the
disk. The running template omits those old-source mounts. The existing Controller
record retains exact retired claim receipts until shared import commits the
successor; the existing transfer-completion call then verifies the successor and
retires only those claims. Failed cleanup preserves that progress for replay.
Filesystem tests passed partial copies, interrupted publication/restoration, both
transfer directions, mixed scope selections and combined image replacement in
default and strong mode. The live default-mode test passed both transfer directions,
same-disk preservation, completed replay and exact old-claim retirement. The shared
Controller's persisted import and the complete K11 journey remain separately unqualified.

Configuration changes that keep the image, privilege mode and storage layout now
quiesce the old workload before updating the same StatefulSet. Data claims and
unchanged SSH configuration retain their exact receipts. The replacement Pod
returns through closed admission; a lost template-update reply reconciles the
same result. Focused API tests cover quiescence, retained identities and replay.

Changes between default and strong mode now reuse offline preparation on the same
disk and update the owned policy resources. Provider tests cover both directions,
unchanged claim receipts and refusal of an unadvanced intent. The actual filesystem
test passed interrupted preparation and replay in both directions with the same
image, preserving data and SSH identity. This is not live strong-mode admission
qualification. The public project contract fixes the runtime account to `developer`.

Explicit image replacement now refreshes the existing environment disk while
offline. The original embedded workspace and Codex directories are moved aside
on that disk before replacing image-derived files, then restored. Separate data
claims remain untouched. Durable progress permits replay after an interrupted
copy or restore without discarding acknowledged data. No second environment
claim or old operating-system backup is created. Routine Codex updates keep
their existing in-place or next-start paths.

The actual filesystem script passes interruption checks after workspace
preservation, during image copying and during restoration, plus completed-operation
replay. These check file bytes, Git metadata, permissions, inodes and SSH identity
in a default embedded layout and a strong separate-volume layout. The seed-to-runtime
handoff now proves the seed Pod absent at zero replicas before changing the template;
API tests cover a lost template reply. A live run preserved the StatefulSet and claim
UIDs, workspace files and Codex authentication while loading the successor image's
files. Completed-operation replay passed with the same compute-instance identity;
this bounded evidence does not establish complete K11 acceptance.

The installed Controller default-mode case introduced in `faf29a3` passed in
1,110.94 s with Controller `66c3d9bd`, base `0d915946` and the private successor
`7cf979bd` recorded below. It observed the successor's image-seed container exit
73 and restart while the primary remained waiting, then recovered the original
operation to completion. The test discarded that completion before native import,
restarted the Controller, and replayed the exact original key and operation ID.
The completed receipt digest, admitted Pod/container/process/runtime/generation,
StatefulSet and claims stayed unchanged. Workspace and Codex bytes, directory
inodes, permissions and SSH identity survived; a post-completion `/etc` marker
proved replay did not reseed. The same upstream thread made a second source edit,
and immutable tests plus new independent assertions passed. Public uninstall and
independent checks found only four base namespaces, no PersistentVolumes or fixture
CLI processes, and no owned profile on any of the three nodes. This qualifies
prepared private selection and a simulated discarded completion at the native
administration boundary, not public image selection, arbitrary in-flight API loss,
strong/separate-volume replacement or complete K11.

The automated connected sequence passed in 564.41 s with the registered SSH
workspace described above. Public launch and exec created and used the
Controller-owned environment. A removal dry-run made no changes;
retained removal stopped all compute and preserved all four exact claim/volume
bindings. Complete uninstall was interrupted after environment removal, before the
three installation claims were deleted. The saved preview and progress remained
exact, setup was refused during removal, and the public command resumed cleanup.
Assertions verified namespace and volume disappearance, node-profile removal, and
retirement of native installation/runtime/project selections while retaining the
cluster. Public uninstall directly from a running environment also passed without
replay (307.44 s). These results use imported images and synthetic prepared
registration; public setup, retained reinstall and complete K27 remain unqualified.

Node cleanup requests Kubernetes' defaulted ephemeral storage explicitly. Namespace
deletion uses one exact-UID optional metadata observation, resource-version deletion
preconditions, and authenticated DELETE-404 as absence; changed UIDs and failed reads
remain errors. Controller-owned environment deletion waits for ordinary garbage
collection through the existing bounded exact-object watch, without repeating
DELETE. The API regression covers pending deletion through completion and replay
without mutation, alongside the other 13 storage tests. The live harness preserves
the native `ProgramData` and `CODEX_HOME` settings used by OpenSSH and client
registration; it changes no product directory checks.

Installation qualification now waits for its exact owned check claim to bind before
starting check Pods. This watch has a five-minute initial-provisioning bound for
ConfigMap propagation, provisioner reload and reconciliation backoff; ordinary Pod
startup retains its separate two-minute bound. It reuses the existing finite API
watch and refuses a changed claim UID. No provisioner restart or infrastructure
mutation is used to force readiness.

## Candidate

Checkout `3d6f727ab66e65a28042f0350b69778f085126f5` plus the accompanying
uncommitted WP-026 changes, tested with Rust 1.94.1 on native Windows and Linux
amd64. Live verification uses the existing disposable three-node local k3d
Kubernetes 1.36 cell, without CNI NetworkPolicy enforcement.

The installation, environment and private-control runs use namespace-engine image
`sha256:03224940e6203b6f47067aac2fa67f3c658e1e9a4717b2d537c50ee7eeed1c09`;
its executable digest is
`sha256:ead756c9cf6e2fc0a51b184ae3381b1c7ed4ad378cfa5921219133854b7dc687`.
The packet-fixture base image is
`sha256:fb8ac524d83909e47e80474195f7cbc6058e762cebbe0716d1587921ad534e9d`.
These are qualification inputs, not published release support claims.

The later full Controller and engine builds produced local image indexes
`sha256:e1595cc6da0efa7425c176e5e72435f645765e993101436fefabbd592ea13fc3`
and `sha256:548ba08a1c812d25d69d15af0b5b2c339668df412617e8c84ccea1753bf275c9`.
Both were imported and their pins checked on all three fixture nodes. The engine
executable, required notice files and nftables 1.1.7 smoke check passed. Its full
build exposed changed libcap, Brotli and ncurses packages; their recipe hashes and
source notices were reviewed and updated, and notice assembly passed. The build
now names each unreviewed package instead of returning only a generic failure.
These builds preceded the final native Namespace cleanup correction; no frozen
release, anonymous registry publication or complete image acceptance is claimed.

The connected launch correction used Controller index
`sha256:6dbd10bc8c331be6fcdf71078fc9ce6e9fe50711f5d893764255b1e096eff981`.
The installed upgrade selected
`sha256:be586751a0a2e9c677fc7ef808fe6f4249fc80f30dd9e2560d634296c6fb69ab`,
which includes the typed owner administration and retained native control socket.
Both use the existing Dockerfile's `runtime` target and imported local pins;
they do not establish complete release packaging or public image delivery.
The subsequent public launch/exec and garbage-collection correction use Controller
`sha256:f890b2b2006cd769162991bf22b05c315c5f02886275e2cf408880f9989d5516`,
also built from the `runtime` target and verified on all three fixture nodes.
Engine `548ba08a`, Hub `c215ce0e` and base `b65a68ee` remain the fixture inputs
whose complete digests are recorded in this report.

## Implemented effects

- Typed installation/connection records, namespace binding, cluster discovery,
  storage preparation, scoped authority and system workload builders.
- The public `runtime add` parser and shared installation sequence now persist
  connection/namespace/deployment progress in the existing operations store and
  journal before effects. Image checks use anonymous registry access; setup
  qualifies storage, sandbox and packet behavior before starting system workloads.
  The executable selects the Kubernetes provider from the generated deployment.
  Its real installed Controller answered private quota and project-list requests;
  repeating setup preserved the Pod UID, container ID and restart count. Successful
  public installation remains unproven.
- The built native CLI rejects a missing context and an unavailable Controller
  image through `spacesuit runtime add NAME --context CONTEXT --format json`.
  Both returned exit 2; the latter named `K8S_IMAGE_UNAVAILABLE`. The four fixture
  Namespace UIDs stayed unchanged, and no runtime, installation record or mutation
  journal was saved for the unique test name. The unavailable image was explicitly
  selected through `SPACESUIT_RUNTIME_CONTROLLER_IMAGE` on `registry.invalid`.
- Generated Hub defaults now use the hosting design's own CPU, memory and scratch
  bounds instead of the Controller's larger bounds. Runtime Clippy and formatting
  passed; the earlier live control fixture does not qualify these resource limits.
- An added-node test installs the engine before adding one temporary worker.
  A check Pod remains closed with an explicit missing-seccomp-profile error, then
  starts automatically in the same Pod after the unchanged DaemonSet installs
  the exact profile. User-namespace mapping, active seccomp, engine executable
  identity and token absence pass. Setup discovery also verifies the new node's
  compatible prerequisites, shared storage and unchanged address/profile facts;
  cleanup preserves every original Node UID. Candidate image imports are fixture preparation,
  not public-image availability evidence. Exact Namespace, worker UID and container
  cleanup pass, restoring the three-node fixture. This is a sandbox check Pod,
  not Controller-driven project launch or useful Codex work.
- The real setup qualification passed on all three nodes: a shared temporary
  claim retained its marker and SQLite data across node changes; fsync/rename,
  WAL/locking, user-namespace sudo, denied NET_ADMIN and Codex sandbox confinement
  passed. Positive API/public-HTTPS controls preceded installed baseline rules;
  the rules blocked the API while preserving public HTTPS. Temporary check
  Pods and the claim were removed before qualification returned.
- Installation storage retirement waits for exact Namespace absence and volume
  reclamation, then removes only the matching generated provisioner entry under
  UID/resourceVersion preconditions. The live fixture removed its source claim,
  volumes and namespaces through normal garbage collection and retired that entry.
- One continuing kube-rs executor; exact Pod/container selection, API exec and
  SSH forwarding. Finite captured exec drains stdout/stderr concurrently with
  stdin, shares one output limit, and closes its tasks on cancellation/timeout.
- Independent Hub replica changes preserve its claim and do not mutate the
  Controller. The installed private-control test authenticated both directions,
  created an environment credential, and retained the same public key and claim
  through an independent Hub stop/start while Controller health remained available.
  The expanded fixture also passed authenticated Controller authority checks:
  exact Namespace reads, workload configuration CRUD, named TLS Secret patches,
  the two exact-name Hub reads and owned engine exec succeeded; 26 representative unauthorized API requests
  returned 403. A short-lived token was bound to the installed Controller Pod and
  ServiceAccount. Its actual projection was inspected, and the running Controller
  used it to publish both TLS Secrets. Hub and engine token absence was checked
  through actual exec as well as Pod mounts; the foreign Secret canary survived.
  Setup's protocol readiness check passed with the Hub running and independently
  stopped. It executes bounded health commands in both installed service Pods,
  checking both authenticated directions while each private key stays in its Pod.
  Readiness waits preserve the final typed failure and identify the failed direction.
  Native private administration checks the owning StatefulSet, Pod
  UID and pinned image before accepting stdin.
- The shared administration adapter now uses that native Kubernetes transport
  and the same response decoder as Docker. A real kube-rs exec framing test
  delivers binary input above the ordinary control-frame limit, preserves EOF
  and checks post-exchange identity. Lost status or a replaced Pod/namespace is
  uncertain and is not replayed; foreign or unreadable targets receive no input.
  Ordinary administration requires the serving Controller. Offline cleanup now
  reuses its installed Pod and claim for the existing one-shot commands after
  the serving process stops. The installed check confirms the ordinary socket is
  closed, both one-shot protocols work, repeated maintenance keeps the same Pod,
  and maintenance restart preserves the exact claim and volume binding.
- API-observed Hub ingress binds the ready Pod's IPs and UID to its current owned
  StatefulSet. The live check rejected ingress while Hub was stopped and observed
  the replacement UID after restart. The Controller identity could read only
  `pods/hub-0` and `apps/statefulsets/hub`; other names, lists, watches and mutations
  remained forbidden. This qualifies the discovery adapter, not a complete
  Controller-driven Radio environment launch.
- Resource handles bind namespace/object UIDs, logical ownership and intent.
  Reads distinguish exact absence from failed observation. Deletion uses a
  fresh UID/resourceVersion precondition and preserves pending/uncertain results.
- Retained compute scaling patches only the exact StatefulSet's replica count
  under fresh UID/resourceVersion preconditions. It preserves the Pod template,
  claims and storage policy, refuses unsafe retention or multiple replicas, and
  reconciles a lost reply without another write. Its receipt does not assert
  admission or termination; shared lifecycle observation still owns those claims.
  Stop waits for the StatefulSet to observe its current zero-replica generation
  as well as exact Pod absence. Partial-creation cleanup re-reads owned Pods after
  that confirmation before it can remove storage.
- Physical observations bind process, boot, storage, security and installed
  network evidence to the same environment. Partial or crossed observations
  cannot report ready; schema-derived cases cover both privilege modes.
  The owner-approved storage correction records the PVC's bound `volumeName`
  alongside its exact claim UID. It requires no Controller PersistentVolume read.
- The environment adapter now creates the owned disk/StatefulSet, seeds the image
  once, installs retained directory mounts and opens the protected supervisor only
  after engine read-back. Retained start/stop validate the common effect envelope;
  failures after effects retain mutation uncertainty. The live adapter test passed
  first boot, deliberate Codex drain/restart, retained stop/start with a new boot,
  persistence of installed-filesystem and workspace changes, and removal of
  temporary files. Initial seeding creates the selected Codex home before opening.
  This is physical-adapter evidence; the shared Controller launch remains open.
- The protected supervisor distinguishes deliberate Codex drains from unexpected
  exits. Its fixed stop/start requests bind the current boot and process generation;
  stopping uses the managed child's kernel process descriptor. The real Linux
  process fixture passed a same-boot drain/restart, rejected stale stop requests,
  and still restarted closed after unexpected child failure. No credentials were
  used. The Kubernetes adapter also passed exact listener/proxy lifetime capture,
  connected-proxy drain and quiescence against the real Codex processes. Its shared
  `RuntimeProvider` implementation and Controller selection now compile; the
  installed Controller now answers administration; its project launch remains open.
- The shared provider's process-effect envelopes now carry fresh observed
  readiness and generation. The live adapter test also passed SSH public-key
  projection, retained host-key comparison, and the declared API SSH forward.
  These checks do not establish authenticated native-client useful work.
- The shared Controller's typed owned set retains exact resource receipts across
  Pod replacement and stop. Resource versions do not change ownership; the primary
  receipt and boot identity fence the current Pod/container. Policy observations
  must identify the owned policy Pod and Service, and readiness needs evidence for
  every selected claim. Cleanup previews preserve unselected data scopes on the
  environment disk as well as separate claims.
- Read-only runtime discovery checks all three namespace UIDs, the supported
  Kubernetes version and ready owned engines with pinned images. Capability inputs
  bind the selected runtime, workload namespace and installation qualification;
  no Node API permission or machine-local connection path enters those inputs.
- The configuration compiler produces the Kubernetes v2 physical plan with its
  matching backend component ID and bound installation, qualification and source
  digests. Public configuration identity stays unchanged. Default-mode engine
  requests remain visible but ineffective; strong engine grants fail before
  effects. Strict plan decoding preserves both provider variants and rejects
  mixed component IDs or changed physical bindings with stale fingerprints.
- Closed provider request and prepared-source records validate operation-specific
  fields, namespace/owner identities, collection bounds, source paths and the
  installation's shared-claim binding. Discovery binds its exact deployment digest
  into compiler preparation. A mocked-API discovery-to-plan test exercises this
  connection; automatic source mapping and Controller-driven execution remain pending.
- File/context publication and dedicated Codex authentication now use the shared
  projections materializer. Docker supplies its existing ownership/admission gate
  and exec boundary. Batching, target checks, context encoding and receipts have
  one implementation; partial publication and invalid post-write replies preserve
  uncertainty. Authentication bytes and their transient integrity digest travel
  only on stdin. The Kubernetes exec adapter now gates these shared publishers on
  current boot and network observation; the existing owned set retains its prepared
  workspace ID for context receipts. Real file and synthetic authentication
  publication passed, including actual contents, UID 1000 and mode 0600. Managed
  requirements reconciliation also passed. Controller integration remains unproven.
- The external namespace engine installs and reads back the shared baseline
  program, detects observed drift, installs drop-all and removes only a
  quiesced target. The node installation automatically installs the unconditional
  sandbox profile and creates the namespace mount directory when necessary.
- Private control TLS verifies exact service identities in both directions.
  The Hub listener uses its existing owner queue and handlers with the closed
  Controller action subset. Generated workloads expose the existing Hub Service
  port and mount each service's own existing TLS Secret read-only. The Controller
  client never retries a mutation and retains uncertainty after invalid/lost output.
- Coherent projected credentials reload without restarting the Hub. Expired or
  missing material closes the private endpoint; local administration continues.
  A bounded ordinary health request also advances confirmation when the Hub is
  disabled or the Controller restarts with unchanged trust. Renewal requires
  fresh valid responses in both directions, not merely a handshake.
  The installed owner loop also passed automatic renewal: a valid retained
  generation reached its renewal deadline, both running endpoints accepted the
  replacement and rejected old peers, and Pod/container, claim and Secret
  identities remained unchanged. The fixture prepared the near-deadline state
  only while its Controller was stopped; after starting that fixture generation,
  it made no Secret edits or service restarts to drive renewal.
  The subsequent installed run also rejected absent, untrusted, wrong-name,
  wildcard/common-name-only, wrong/missing-usage, expired and future peers at both
  endpoints, using the same certificate cases as the focused TLS tests. A valid
  Controller identity could not enable the Hub through its private endpoint.
  Interrupted second-Secret publication closed the Controller endpoint and its
  existing connection while private administration remained available; installation
  readiness correctly failed. Restoring the original exact permission allowed
  automatic recovery. Both projected clients became healthy, both endpoints retired
  old connections and credentials, and process/disk/Secret identities stayed fixed.
- The candidate image workflow includes the existing `network-engine` Dockerfile
  target for Linux amd64, with the same SBOM/provenance and vulnerability/secret
  scan requirements as the other installation images. Registry publication and
  signed-artifact qualification remain open.
- The private release publisher now requires the namespace-engine image alongside
  the base, Controller and Hub images. Its previous three-image archive check
  rejected the complete installation bundle. The existing archive test reproduced
  that failure before the fix and now independently supplies all four components,
  with missing/substituted components rejected. No publication was performed.

## Verification

| Command | Outcome |
|---|---|
| `python -m unittest discover -s release -p 'test_*.py'` | PASS: 19 tests, 0.235 s on the `a75e6fa` checkout with the four-image publisher amendment; local archive validation only, no signing or registry qualification. |
| `cargo test --locked -p spacesuit-core --lib host_control::admission::tests -- --nocapture` | PASS: 6 tests, 0.10 s after 35.94 s compilation; canonical admission validity and enforcement-state evidence. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib --test contract -- --nocapture` | PASS: 87 unit and 30 contract tests; 13 live cases explicitly ignored. Includes historical admission, observation loss, current drift, confirmed stops and resource round-trips. |
| `cargo test --locked -p spacesuit-runtime --lib --bin spacesuit-runtime-controller -- --nocapture` | PASS: 106 library and 5 Controller tests; 12 live cases explicitly ignored. Includes persisted observations and reconciliation of a retained stop after Controller reopen. |
| `cargo test --locked -p spacesuit-cli --bin spacesuit -- --nocapture` | PASS: 172 tests, 4 live cases explicitly ignored, 42.36 s; includes degraded historical proof and no-history stopped/unknown public status. |
| `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-kubernetes -p spacesuit-runtime -p spacesuit-cli --all-targets --all-features -- -D warnings` | PASS: 29.23 s after the admission-status repair. `cargo fmt --all -- --check` and `git diff --check` also passed. |
| `target/debug/deps/spacesuit_runtime-639f0590ce7b68a0.exe installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall --ignored --exact --nocapture` | PASS: expanded test, 583.61 s; foreign ConfigMap UID/data and selected synthetic SSH originals preserved through retained and complete removal, original Node and StatefulSet identities checked, and exact cluster-object cleanup verified. Independent namespace, volume, node-profile, native-selection and fixture-process cleanup passed. The binary was built by the Runtime suite above; installed CLI/Controller pins remain the earlier private candidates. |
| `cargo test --locked -p spacesuit-runtime --lib installation::live_tests::performance::actual_codex_attachment_on_prepared_strong_environment -- --ignored --exact --nocapture` | PASS: 1 test, 918.46 s after 38.53 s compilation; native Codex 0.162.1 attached to the prepared strong environment on the exact thread/workspace, preserved independently tested work and exited gracefully without forced cleanup. Attachment readiness was 50,501.721 ms, one unmeasured sample above the advisory 6 s target. Public uninstall and independent cleanup passed. |
| `cargo test --locked -p spacesuit-core --lib operations::contract::tests -- --nocapture` | PASS: 6 tests after 42.00 s compilation, including canonical Docker/Kubernetes status compatibility and unknown-provider refusal. |
| `cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::controller_loss::registered_model_control_continues_during_controller_loss -- --ignored --exact --nocapture` | PASS: 1 test, 1,095.69 s after 36.83 s compilation; actual same-thread edits, steering, interrupt and retained authenticated reconnect during Controller absence, immutable independent tests, exact boot/process/runtime/policy/claim identities, restoration and public uninstall. Separate namespace, volume, three-node profile and fixture-process cleanup passed. Private prepared pins only. |
| `cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::image_replacement::registered_image_replacement_recovers_seed_interruption_and_discarded_completion -- --ignored --exact --nocapture` | PASS: 1 test, 1,110.94 s after 40.75 s compilation; installed default-mode interrupted replacement, discarded completion, original-operation replay after Controller restart, preserved identities/data, same-thread independently verified work and public cleanup. Private prepared selection only. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects::storage_tests -- --nocapture` | PASS: 14 tests, 1.32 s, including ordinary deletion completion, replay without mutation, retained inspection after a Controller image change, stale-creation refusal and changed-qualification admission refusal |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib installation::removal::tests::namespace_removal_observation_accepts_gc_but_refuses_replacement_and_failed_reads -- --exact` | PASS: 1 test, 0.01 s, after replacing the racy Namespace read pair with one optional metadata observation |
| `cargo test --locked -p spacesuit-runtime --lib installation::live_tests::public_removal_retains_exact_bindings_and_resumes_complete_uninstall -- --ignored --exact --nocapture` | PASS: 564.41 s; public registered SSH acquisition/exec, exact commit, offline reuse, protected keys, dry-run, four-claim retention, interrupted uninstall and exact namespace/storage/node-profile/native-selection cleanup. Setup and registration used imported images and synthetic prepared inputs. |
| `cargo test --locked -p spacesuit-cli --bin spacesuit commands::runtime::kubernetes::tests::ssh_binary_exchange_reaches_the_peer_before_eof -- --exact --nocapture` | PASS: 1 test; a binary frame reaches the buffered pipe's peer before the next response/EOF |
| `cargo test --locked -p spacesuit-cli --bin spacesuit commands::foundation::desktop_ssh::tests -- --nocapture` | PASS after the verifier correction: 9 tests, 1 explicitly selected live case ignored, 42.33 s |
| `cargo test --locked -p spacesuit-cli --bin spacesuit --quiet` | PASS: 165 tests, 4 explicitly selected cases ignored, 42.69 s after the native SSH forwarding correction |
| `cargo test --locked -p spacesuit-runtime --lib readiness_ -- --nocapture` | PASS: 9 tests, 26.53 s, including service DNS readiness, Docker endpoint restrictions and retained readiness/recovery. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib installation::removal::tests -- --nocapture` | PASS: 2 tests, 0.01 s; GET/DELETE garbage-collection races, exact preconditions, changed UID, denied access and API failure without replay. |
| `cargo test --locked -p spacesuit-runtime --lib installation::live_tests::model::system_upgrade::registered_model_work_continues_through_controller_upgrade_and_rollback -- --ignored --exact --nocapture` | PASS, 964.63 s. Public exec and three independently verified same-thread model edits across private Controller upgrade/rollback; exact healthy process/Pod/runtime/claims preserved and public cleanup passed. Complete K24 is not claimed. |
| `cargo clippy --locked -p spacesuit-runtime --all-targets -- -D warnings` | PASS: 57.36 s after the public-removal witness correction |
| `cargo check --locked -p spacesuit-cli --all-targets` | PASS: 21.64 s after separate storage and the shared confirmed-removal input were connected |
| `cargo test --locked -p spacesuit-provider-kubernetes storage_tests --lib` | PASS: 9 cases, 1.08 s after making the seed handoff one stopped-template/start update; covers scope selection, retained receipts, missing storage, selected claim provisioning, captured environment bindings, explicit image/rebuild intent, quiescence and lost-reply recovery |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib --test contract --quiet` | PASS after the SSH and garbage-collection corrections: 78 unit tests, 8 explicitly selected tests ignored, and 29 contract tests (1.49 s / 0.73 s). Includes exact claims, image/rebuild intent, quiescence, lost-reply recovery, changed storage layouts, partial retirement and ordinary deletion completion. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects -- --skip runtime::objects::seed_tests` | PASS after storage and default/strong transitions: 15 tests in 1.35 s |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects::seed_tests::offline_image_refresh_preserves_data_and_recovers_interrupted_filesystem_steps -- --ignored --exact --nocapture` | PASS after default/strong transitions: 14.21 s; two transient network-disabled containers, including interrupted mode changes, restored data/metadata and completed-operation replay |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects::seed_tests -- --ignored --nocapture --test-threads=1` | PASS after storage transitions: 2 tests, 17.72 s; four transient network-disabled containers covering both directions, partial copying, source retention and completed replay |
| `cargo clippy --locked -p spacesuit-provider-kubernetes --all-targets -- -D warnings` | PASS after the Namespace cleanup race and retained system-image binding corrections: 6.16 s; formatting and diff whitespace checks also pass |
| `cargo build --locked -p spacesuit-cli --bin spacesuit` | PASS after the native SSH verifier correction: 16.92 s |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects::seed_tests::offline_image_refresh_preserves_data_and_recovers_interrupted_filesystem_steps -- --ignored --exact --nocapture` | PASS: 7.41 s, actual Linux filesystem interruption/replay in two transient network-disabled containers; tmpfs only, automatic removal. Base image `904a33aa` below. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects -- --include-ignored` | PASS: 12 cases, 7.87 s, including the filesystem interruption test with current-supervisor image `b65a68ee`; all transient containers removed. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib runtime::objects -- --skip runtime::objects::seed_tests` | PASS: 12 cases, 0.91 s (30.76 s compilation), including writable-mount API defaulting while rejecting changed access |
| `cargo clippy --locked -p spacesuit-provider-kubernetes --all-targets -- -D warnings` | PASS: 7.45 s after the writable-mount readback correction |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-runtime -p spacesuit-cli --all-targets -- -D warnings` | PASS: 13.87 s after the SSH and garbage-collection corrections |
| `cargo clippy --locked -p spacesuit-cli --all-targets -- -D warnings` | PASS after the native SSH verifier correction: 26.93 s |
| `cargo fmt --all -- --check` and focused `git diff --check` | PASS after the environment-input, startup-diagnostic and native-command changes |
| `cargo test --locked -p spacesuit-provider-kubernetes --test contract` | PASS: 29 cases, 0.76 s after separate storage wiring |
| `cargo test --locked -p spacesuit-provider-kubernetes startup_ --lib` | PASS: 2 cases; failure phase classification and exclusion of raw status messages |
| `cargo test --locked -p spacesuit-provider-kubernetes provider_failure_retains_authored_diagnostic --lib` | PASS: 1 case; reason/phase propagation preserves mutation uncertainty and retry semantics |
| `cargo test --locked -p spacesuit-cli foundation::desktop_ssh::tests --bin spacesuit` | PASS: 9 unit cases; 1 installed-client case remains explicitly ignored |
| `cargo test --locked -p spacesuit-provider-kubernetes resource_quantities_match_kubernetes_canonical_readback --lib` | PASS: 1 case; explicit scratch requests match canonical readback |
| `cargo build --locked -p spacesuit-cli --bin spacesuit` | PASS: 72 s; native public setup refusal checks above also pass. An initial build exhausted the local drive; compressing the task's incremental compiler cache allowed the unchanged build command to succeed. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::nodes::installed_engine_prepares_added_node_and_unblocks_waiting_sandbox -- --ignored --exact --nocapture` | PASS: 162.93 s; new-node prerequisites, missing-profile refusal, automatic profile installation, same-Pod confined start, exact fixture cleanup and original Node UID preservation. Uses Controller `937f4667`, engine `229b0f6e` and base `904a33aa` image digests recorded in this report. |
| `cargo test --locked -p spacesuit-provider-kubernetes --quiet` | PASS: 49 unit tests and 27 contract tests; 2 explicit live tests ignored by this command |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib installation::control::admin_exchange_tests -- --nocapture` | PASS: 6 real kube-rs framing/identity cases, 0.47 s, including deployed-provider selection and private input/EOF/status boundaries; no live-cluster claim |
| `cargo test --locked -p spacesuit-runtime administration::tests --quiet` | PASS: 4 tests; shared response assertions run against both resource-set types |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib resources:: -- --nocapture` | PASS: 5 cases after fixture cleanup |
| `cargo test --locked -p spacesuit-core --lib network_control:: --quiet` | PASS: 35 tests; 1 explicit live test ignored |
| `cargo test --locked -p spacesuit-core --lib runtime_control:: --quiet` | PASS: 48 tests, including all three Hub frame bounds |
| `cargo test --locked -p spacesuit-core --quiet` | PASS: 317 tests, including all 82 configuration tests; 1 explicit live test ignored. Supersedes the four earlier compiler failures and fixes the newly exposed typed-discriminator round-trip failure. |
| `cargo test --locked -p spacesuit-core -p spacesuit-provider-docker --lib --quiet` | PASS after shared materializer extraction: 323 Core and 140 Docker tests; 1 explicit live test ignored in each package |
| `cargo test --locked -p spacesuit-core projections::materialize --quiet` | PASS: 6 cases cover binary publication, both batch limits, cleanup ordering, partial effects and bounded context replies |
| `cargo test --locked -p spacesuit-provider-docker --lib authentication --quiet` | PASS: 6 cases after moving the authentication integrity digest to private stdin |
| `cargo test --locked -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_publishes_codex_authentication_one_way_and_atomically -- --ignored --exact` | PASS: 15.40 s; real atomic publication, permissions, one-way host/environment behavior and owned cleanup |
| `cargo clippy --locked -p spacesuit-provider-kubernetes --all-targets -- -D warnings` | PASS after request/source records and discovery-to-plan binding |
| `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker --all-targets -- -D warnings` | PASS after shared publication and private authentication framing; formatting and whitespace checks also pass |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-runtime --all-targets -- -D warnings` | PASS after native administration and retained compute scaling |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-radio -p spacesuit-runtime --all-targets -- -D warnings` on Windows | PASS |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-provider-docker -p spacesuit-runtime -p spacesuit-cli --all-targets -- -D warnings` on Windows | PASS after the approved schema correction and strict plan decoder fix |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-radio --all-targets -- -D warnings` on Linux | PASS |
| `cargo test --locked -p spacesuit-radio --lib --quiet` on Linux | PASS: 521 tests; 1 explicitly ignored case |
| `cargo test --locked -p spacesuit-runtime --test kubernetes_hub_control --bin spacesuit-runtime-controller --quiet` on Linux | PASS: 9 Controller tests and the real-Hub TLS integration test (8.28 s) |
| `cargo test --locked -p spacesuit-runtime --lib --quiet` on Linux | PASS: 95 tests, 2 explicitly ignored cases; includes the shared activation/native-control separation and Docker status regression |
| `cargo check --locked -p spacesuit-runtime -p spacesuit-provider-kubernetes --all-targets --quiet` on Linux | PASS; the private TLS server selection remains unused until executable wiring is complete |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::namespace_engine_installs_inspects_cuts_drift_and_removes_one_target -- --ignored --exact --nocapture` | PASS: 166.21 s with engine `548ba08a`, including a held connection cut off after drift and complete node-profile/namespace cleanup; exact pins and bounds above. |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::installation_qualifies_storage_sandbox_and_packet_protection_on_each_node -- --ignored --exact --nocapture` | PASS: 274.13 s, all three nodes, installed Controller administration, repeated setup without process replacement, offline one-shot administration with closed ordinary admission, exact claim retention across maintenance restart, and normal cleanup |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib installation::storage::tests --quiet` | PASS: 3 cases, including exact entry retirement and preservation of unrelated configuration |
| `cargo test --locked -p spacesuit-provider-kubernetes --test contract --quiet` | PASS: 28 cases after the approved storage observation correction |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-runtime -p spacesuit-cli --all-targets -- -D warnings` | PASS after the installer qualification, storage retirement and approved observation correction |
| `docker --context desktop-linux run --rm --network none spacesuit-supervisor-build:wp026-provider cargo test --locked --offline -p spacesuit-admission-supervisor --lib --bin spacesuit-admission-supervisor` | PASS: 8 Linux unit tests, including kernel security facts and drained-process inventory |
| `docker --context desktop-linux run --rm --network none spacesuit-supervisor-build:wp026-image-replacement cargo test --locked --offline -p spacesuit-admission-supervisor --lib --bin spacesuit-admission-supervisor` | PASS: 8 current-source Linux unit tests, 2.19 s after 11.55 s compilation |
| `cargo test --locked -p spacesuit-admission-supervisor --test protected_boot -- --ignored --nocapture` | PASS: 24.63 s; closed startup, deliberate drain/restart, stale generation refusal and unexpected-child failure |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib installation::objects::tests::resource_quantities_match_kubernetes_canonical_readback -- --exact` | PASS: resource quantities use the API's canonical representation |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-provider-docker -p spacesuit-admission-supervisor --all-targets -- -D warnings` | PASS after the environment/process adapter and shared image parser changes |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::environment_seeds_once_admits_and_preserves_disk_across_retained_restart -- --ignored --exact --nocapture` | PASS: 615.94 s, including installation qualification, admission, listener/proxy drain, fresh process-effect envelopes, shared file/authentication publication, SSH identity/API forwarding, confirmed retained stop/restart, offline image replacement on the original disk, both storage-transfer directions, completed-operation replay with unchanged compute identity, exact old-claim retirement and normal cleanup |
| `cargo test --locked -p spacesuit-runtime --bin spacesuit-runtime-controller --quiet` on Windows | PASS: 5 tests, including generated deployment selection for serving and one-shot commands, and rejection of conflicting target arguments |
| `docker --context desktop-linux build --progress plain --target runtime --file images/runtime-controller/Dockerfile --tag spacesuit-runtime-controller:wp026-provider .` | PASS: Linux Controller and both provider implementations compile; qualification image `sha256:911460834dff8cbfa65622b7b92f629160de4b561406b10a80d2e95b4cbb1adf` |
| `cargo test --locked -p spacesuit-core -p spacesuit-provider-docker -p spacesuit-provider-kubernetes --lib --tests --quiet` | PASS: 325 Core, 138 Docker, 51 Kubernetes unit and 28 Kubernetes contract cases; explicit live tests remain separately invoked |
| `cargo clippy --locked -p spacesuit-core -p spacesuit-provider-docker -p spacesuit-provider-kubernetes -p spacesuit-runtime --all-targets -- -D warnings` | PASS after the shared process/package helpers and Controller selection |
| `docker --context desktop-linux build --progress plain --target runtime --file images/radio-hub/Dockerfile --tag spacesuit-radio-hub:wp026-provider .` | PASS: Linux Hub qualification image `sha256:fb2b0d2a22e35f35b646a46d601c1c694838f6d631e6f20b6254b12f15f4f1ec` |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib network::live_tests::control::installed_private_control_survives_independent_hub_restart -- --ignored --exact --nocapture` | PASS: 525.14 s, including setup qualification, the approved exact-name Hub reads, 26 unauthorized-request refusals, current/replacement Hub binding, both installed TLS directions, invalid-peer/owner-action rejection, independent Hub restart, interrupted automatic renewal, readiness refusal/recovery, old-connection retirement and normal cleanup |
| `cargo test --locked -p spacesuit-provider-kubernetes --lib --tests --quiet` | PASS after Hub discovery and offline administration: 56 unit and 28 contract cases; 6 explicitly selected live cases excluded from this command |
| `cargo clippy --locked -p spacesuit-provider-kubernetes -p spacesuit-runtime --all-targets -- -D warnings` | PASS after offline administration and the setup/removal interlock: 23.82 s |
| `docker --context desktop-linux build --progress plain --file images/runtime-controller/Dockerfile --tag spacesuit-runtime-controller:wp026-provider .` | PASS: release Controller with offline administration and required third-party notices; image `sha256:ceda128bc661f1a5990f77552c325e7cec1ef9799464798a7a0e404f8ecfda18` |
| `cargo fmt --all --check` | PASS after the added-node check |
| `cargo clippy --locked -p spacesuit-provider-kubernetes --all-targets -- -D warnings` | PASS after the final added-node check: 4.97 s |
| `docker --context desktop-linux build --progress plain --target network-engine --file images/runtime-controller/Dockerfile --tag spacesuit-network-engine:wp026-provider .` | PASS: current-source engine image `sha256:229b0f6ead6e34a49b226e62a9a82b2d5362bffa7d9e11b8ee569afa47efdbc7`; executable and required license-file smoke checks also pass |

The offline administration run uses Controller image
`sha256:ceda128bc661f1a5990f77552c325e7cec1ef9799464798a7a0e404f8ecfda18`,
engine `sha256:229b0f6ead6e34a49b226e62a9a82b2d5362bffa7d9e11b8ee569afa47efdbc7`
and the base qualification image recorded below. These are imported local
qualification images; registry publication is not claimed. This bounded result
does not establish the complete public runtime removal command.

The current private-control run uses Controller image
`sha256:937f466739c94dc53e2e3a8892f73d3069a3d866effc86c4985b27c7d2231094`
and Hub image
`sha256:c215ce0e901eeaa22323d47c66378e4c4ccadc1b60ce61f09752a3f72dc32568`.
The engine image is `sha256:229b0f6ead6e34a49b226e62a9a82b2d5362bffa7d9e11b8ee569afa47efdbc7`.
It supersedes the narrower earlier control runs. Normal Namespace removal, volume
reclamation and storage-configuration retirement completed. The complete K22
environment journey, including token/authentication refresh and protected useful
work, remains open.

An earlier interrupted-publication run failed at 417.41 s because setup checked
only one authenticated direction and incorrectly reported readiness. Setup now
checks both directions using each Pod's projected credentials. The first recovery
run (438.67 s) then exposed a premature fixture completion check: current Secret
contents and server responses can precede the Controller's projected client files.
The existing bounded recovery wait now requires installed bidirectional readiness
as well. The 483.31-s run passed that complete condition without service restarts
or Secret edits after fixture preparation. Windows Clippy across Kubernetes,
Runtime and Radio passed; the Hub parser test and Hub Clippy also passed on Linux.

The candidate workflow YAML parsed locally, and all seven Bash steps in its two
image jobs passed `bash -n`. Its new engine executable/notices check passed with
both the earlier qualification image and the newly built engine. These are local
checks; no hosted workflow or registry publication was run. All inputs in the 12
Trivy steps also matched the pinned action's declared inputs.

The newly built engine then passed the real namespace install/read-back,
packet-control, drift-cutoff, binary-exec and removal test in 66.18 s. Its executable
digest is `sha256:918968bc98c0b75ffb0e1bd990c1c84c69e3295731a9508caeadfd418d9f2f5e`.
The image was imported into the three existing fixture nodes; this remains local
artifact qualification, with no public registry-delivery claim.

The new engine image passed Trivy 0.70.0, the version selected by the workflow's
pinned action. The scanner image is
`sha256:be1190afcb28352bfddc4ddeb71470835d16462af68d310f9f4bca710961a41e`.
`trivy image --input /scan/engine.tar --cache-dir /cache --scanners vuln,secret --pkg-types os,library --severity HIGH,CRITICAL --ignore-unfixed=false --exit-code 1 --format json --output /scan/result.json --no-progress --timeout 10m`
returned 0: 50 Wolfi packages, no HIGH/CRITICAL vulnerability or secret findings.
It detected no language-specific files, so a separate
`trivy fs /scan/rust/Cargo.lock --cache-dir /cache --scanners vuln --pkg-types library --severity HIGH,CRITICAL --ignore-unfixed=false --exit-code 1 --format json --output /scan/rust-result.json --no-progress --timeout 5m`
checked all 354 locked Rust packages and returned 0 with no HIGH/CRITICAL findings.
The workflow now includes that lockfile check. These results do not establish
image signatures, public availability or complete K32 acceptance.

The live command uses explicit private fixture connection settings and the
pins above. It requires all three node engines to be ready. The existing packet
fixture proves positive hosting-API/public-egress controls, exact program
installation/read-back, protected-API denial with public egress retained,
drop-all after trusted rule deletion, and quiescence before removal. It also
passes 128 KiB of binary stdin through real API exec, receives binary stdout
before stdin is consumed, preserves separate stderr and EOF, and observes exit 7.

The separate Docker authentication command sets
`SPACESUIT_WP008_DOCKER_CONTEXT=desktop-linux` and
`SPACESUIT_WP008_DOCKER_IMAGE=sha256:fb8ac524d83909e47e80474195f7cbc6058e762cebbe0716d1587921ad534e9d`.
It uses synthetic authentication bytes in one temporary environment and removes
its owned container, workspace/session volumes, network and local test directory.
It does not establish Kubernetes environment readiness or credential delivery.

The installation qualification uses the same explicit k3d connection and engine
pin, Controller image
`sha256:911460834dff8cbfa65622b7b92f629160de4b561406b10a80d2e95b4cbb1adf`,
and `SPACESUIT_K8S_NETWORK_TEST_IMAGE=docker.io/library/spacesuit-base@sha256:904a33aa5f7df80f0be95f5142cb6e3c1a6913557987a7ecfe2387a4d971e2ae`.
The images were imported into the fixture nodes; this does not qualify registry
delivery or a final release image. The test checks absence of qualification
Pods/claims before starting the Controller, then confirms normal Namespace
removal, volume reclamation and exact storage-configuration retirement.

The protected process fixture sets `SPACESUIT_WP026_DOCKER_CONTEXT=desktop-linux`,
`SPACESUIT_WP026_BASE_IMAGE=spacesuit-base:wp026-provider` (at
`sha256:f6e9d1f94fccfa822f88ed58d6e876852402915cbf22a234b6be1de3a1a83e65`), and
`SPACESUIT_WP026_SUPERVISOR_BUILD=spacesuit-supervisor-build:wp026-provider` (at
`sha256:737b659ba045591593a77fdbd81138a1663c95892a1a4298cd402018b23d7716`).
These local fixture images are not registry-delivery or release qualification.

The environment adapter run uses the same explicit k3d connection and engine /
Controller pins, with
`SPACESUIT_K8S_NETWORK_TEST_IMAGE=docker.io/library/spacesuit-base@sha256:904a33aa5f7df80f0be95f5142cb6e3c1a6913557987a7ecfe2387a4d971e2ae`.
Only synthetic authentication bytes are used, with no model calls; its elapsed time includes fresh
three-node installation qualification and is not a warm-start measurement.

The expanded offline image test uses a current-source static supervisor built
with the locked workspace dependencies in
`spacesuit-supervisor-build:wp026-image-replacement`
(`sha256:e5263888526771f7b48017163281e4814d117a4682a151240b98a2c158b63cc5`).
It replaces both supervisor executable locations in the existing base fixture,
producing image `sha256:b65a68ee78fbaea1c867680813759fc2c7072b73a3ec0ffe150c3c1f1f33298f`.
The successor adds the single `/etc/spacesuit-image-selection` file containing
`replacement-check`, producing
`sha256:752f1114ecff51922bc80655c23b241f9292d3560fe727fc44adf793c56548d1`.
Use those digest-qualified `docker.io/library/spacesuit-base` references for
`SPACESUIT_K8S_NETWORK_TEST_IMAGE` and `SPACESUIT_K8S_REPLACEMENT_IMAGE`, respectively.
Both were imported into the existing three-node cell. These local fixture layers
do not qualify registry delivery or a final release image.
The deployment record uses Controller image
`sha256:df2adfc161b2dd4a400d1ba6fdc74c19ae9dd1c6fccc28e8aea73d235007e5f5`
and engine image `sha256:229b0f6ead6e34a49b226e62a9a82b2d5362bffa7d9e11b8ee569afa47efdbc7`.

The first expanded run failed during the redundant scale-up after seed handoff
(232.86 s); handoff now changes the prepared template and starts its closed Pod in
one mutation after exact predecessor absence. Two subsequent runs (280.58 s and
272.74 s) reached admission but exposed the old fixture supervisor's rejection of
the current process-generation request. The mismatch reproduced in a transient,
network-disabled container. Rebuilding the supervisor resolved that isolated check:
the current request opens the boot with exactly one observed Codex process.
The rebuilt-image runs initially stopped during setup (178.92 s and 175.93 s).
Imported digest aliases were verified on every node, then live events identified
an unbound check claim: the provisioner had not yet loaded its new storage-class
configuration. The next run recovered through the existing provisioner and reached
retained restart, but failed an outdated assertion that treated the stable
StatefulSet UID as a Pod UID (293.22 s). The corrected assertion requires the
StatefulSet UID to remain unchanged and the Pod UID/admission nonce to change.
Completed-image replay also checks unchanged compute-instance identity. Namespace
and volume cleanup completed; the assertion panic skipped storage-configuration
retirement for that attempt. The separate storage-readiness wait addresses the
observed setup race without changing admission.

The next run passed provisioning after approximately 198 seconds and completed
the image replacement, then failed completed-operation replay (512.28 s total).
A server-side dry-run showed that Kubernetes omits writable mounts' `readOnly:
false` field; the strict comparison had treated that API default as drift. The
comparison now accepts omitted false values for that field while rejecting true.
All current-run namespaces, volumes and storage configuration were normally
removed. The exact configuration entry skipped by the earlier assertion panic
was separately retired after confirming namespace, storage-class and volume
absence, with UID/resourceVersion protection and unrelated entries preserved.

The final expanded run passed in 511.65 s. It completed offline image replacement
and replay with the same StatefulSet and claim UIDs, preserved workspace bytes and
Codex authentication, and loaded the successor image's marker while removing the
old image-derived marker. Retained restart changed the Pod UID and admission
nonce without replacing the StatefulSet. Normal namespace, volume and generated
storage-configuration cleanup completed.

The subsequent live storage-transfer expansion preserved bytes, permissions,
authentication and the admitted replay in both transfer directions, then failed
old-claim retirement (522.50 s). The deletion wait only supported Pods and rejected
an ordinary pending PVC deletion. It now watches the exact claim until disappearance;
the API regression retains claims after DELETE and emits their deletion through
that watch. The focused regression passed (0.79 s), including partial cleanup and
foreign-UID refusal. Normal namespace, volume and configuration cleanup completed.
The corrected live expansion passed in 615.94 s. Transfers into separate workspace
and Codex claims and back onto the environment disk preserved authentication,
file contents and permissions, plus the acknowledged operating-system marker.
Replaying each original request kept the admitted compute identity and later
acknowledged writes. Exact old claims survived until the transfer-completion call
and were absent afterward. The original StatefulSet and environment claim remained;
final Namespace, volume and storage-configuration cleanup completed normally.

An earlier run exposed a 4-KiB aggregate command-output limit: the installed
rules read back as 5,570 bytes. The engine now uses its intended 1-MiB aggregate
limit. The resulting live install/read-back passes. Another run exposed an
absent namespace mount directory on the server before its first ordinary Pod;
the installation now creates that directory through the declared hostPath.

The API fault cases cover foreign ownership, namespace replacement, denied reads,
UID/resourceVersion races and a lost mutation reply. They verify no adapter
retry or replacement. Resource scope/kind/group checks compare directly with
the canonical JSON Schema. Synthetic cases do not establish live acceptance.

Normal cleanup waits for authenticated absence of the exact fixture namespaces.
After the live run, only the four initial namespaces remain. The owned cluster,
its node profile files, image/build caches and shared storage fixture remain
available for subsequent qualification.

## Remaining work

T004-T007 remain in progress and T008 remains pending. The bounded passes above
do not close their complete acceptance cases. Current gaps follow the canonical
[tasks](../../../work-packages/026-kubernetes-hosting/tasks.md):

- **T004 — Default environments and live inputs.** Complete the remaining
  default, native-client, input, isolation and
  Pod-replacement assertions. Public registered SSH Git launch/exec, retained data
  and storage/image transitions, cross-node live-input/copy/refresh behavior and
  default same-thread Codex update have bounded passes. Those journeys used
  prepared registration and imported images; they do not establish complete input
  journeys. Anonymous-registry CLI registration follows the public-image deferral.
  The installed K16 case now passes shared
  live authentication, private histories/workspaces, host-offline continuation,
  explicit in-place refresh and overlapping official token renewal with six
  independently tested edits. The shared native preparation path passed the K28
  registration check without creating an environment or disk. K28 passes actual
  Codex writer/read-only
  access to the selected external cluster, independent boundary checks and exact
  cleanup. The new running export and stopped-export
  refusal assertions are compiled but not live-qualified. The installed default-mode
  image-replacement test passed in 1,110.94 s, including interrupted seeding,
  discarded completion, exact-key replay after Controller restart and independently
  tested same-thread work in the default embedded layout. Broader K11 assertions
  remain unqualified. The test-only image adds 30,819 bytes to the selected base and its
  isolated wrapper check passed one injected copy failure followed by recovery.
  Its index is `sha256:7cf979bd3df60395f77dc0929e6fe222140df35b154d483025f17d04384c31fd`;
  this is neither public image delivery nor signed-artifact qualification.
- **T005 — Real clients.** Qualify the actual CLI, Desktop, VS Code, Slack and
  phone paths through saved registrations, including useful same-environment and
  same-thread continuation with the originating machine off. Native Codex 0.162.1
  attachment smoke passed in 918.46 s on the private prepared strong fixture,
  with exact workspace/thread status, editable composer, preserved independently
  tested files and graceful exit without forced cleanup. The adapter confirms
  configuration before input, observes the command echo before Enter, and then
  requires a fresh exact status card and usable composer. Eleven direct predicate
  checks also passed. Readiness took 50,501.721 ms, above the advisory 6 s target;
  this is one unmeasured sample, not the required distribution. Public uninstall
  and independent namespace, volume, process and three-node profile cleanup passed.
  Broader real-client useful-work journeys and complete K25 remain unqualified.
- **T006 — Strong admission and policy services.** Complete the remaining strong
  isolation, hostname/server, port and protocol assertions. Private-pin useful
  model work, protected requirements at first use/change/removal, running update
  deferral, closed next-start activation and modified-package refusal passed, with
  same-thread continuation and exact cleanup. These results retain their recorded
  image and assertion bounds; complete K23/K33/K34 acceptance remains open.
- **T007 — Recovery, security and operations.** Complete the control/API/engine/
  policy-loss and ownership fault matrix, automatic node recovery and partition
  fencing, quotas/full-storage limits, protected-work credential renewal and Hub
  recovery, Hub upgrade, exact cleanup and shared Docker conformance assertions.
  Private compatible Controller upgrade/rollback, prepared-fixture retained and
  interrupted public uninstall, and established-stream drift cutoff have bounded
  passes. Complete K24/K27/K35 remain open. The new assertions
  for unsupported-state refusal/restoration are compiled; the affected Clippy run
  passed in 27.52 s. They are not live-qualified, and older receipts do not cover
  the expanded cleanup assertions. The public-removal test now also verifies
  retained StatefulSet identity, original Node UIDs, and independent absence of
  the preview-bound StorageClass, ClusterRole and ClusterRoleBinding. The
  test now additionally checks preservation of an exact foreign ConfigMap and the
  selected synthetic SSH source originals after retained and complete removal.
  Canary cleanup uses UID/resource-version preconditions even after an assertion
  failure. The expanded case passed in 583.61 s with the earlier private CLI and
  Controller candidates; independent cleanup found four base namespaces, no
  volumes or fixture native processes, and no profile on any of the three nodes.
  An earlier invocation omitted the required synthetic Git image setting and
  stopped after partial setup; public cleanup and independent checks passed
  before the corrected invocation. Retained reinstall with an environment and
  selected live source is implemented and compiled but awaits public images.
  A bounded installed Controller-loss case now exercises actual managed model edits,
  steering, interruption and authenticated reconnect through the retained route,
  with immutable independent tests, exact boot/process/runtime/policy identities,
  three intended additional turns and public cleanup. The case passed live in
  1,095.69 s using the private prepared Controller `66c3d9bd` and base `0d915946`
  pins. Restoration preserved authority and runtime bindings; independent cleanup
  confirmed the four original namespaces, no volumes, three original nodes with
  no owned profiles, and no fixture native process. The initial attempt stopped
  before effects because full Node objects exceeded the fixture's output bound;
  inventory now reads only kind, name and UID. This pass does not establish the
  later admission-status changes, new-authority refusal under unavailable observation, other
  fault domains or native-client acceptance. Separate API-loss, engine-exec-loss,
  Controller-owned drift recovery, and joint resolver/gateway-outage fixtures are
  authored and compiled. The corrected API-loss, engine-loss and both-mode drift
  recovery and corrected policy-outage cases passed as recorded above;
  the policy case claims local admitted work and reachable retained control during
  the outage, with model work after recovery. Fixture setup before its first saved
  installation record retains an inherited cleanup limitation: inventory detects
  any leftover resource, but unrecorded ownership is not inferred for deletion.
  The K25 attempt above completed all 20 start samples but failed during the
  native-client series before resource sampling. Six CPU/resource fixture unit
  checks passed; allocation preflight and harness checks do not establish live
  CPU/RSS bounds. Measurement is required, while latency targets remain advisory.
- **T008 — Release acceptance.** Freeze the final candidate and reference-cell
  versions, run every required automated k3d case and Docker regression, complete
  signed/public artifact and native-platform qualification, rerun trusted full
  validation and reconcile user documentation. Earlier hosted prechecks, scans
  and validation receipts remain bounded checkpoint evidence. No complete
  frozen-candidate acceptance or G12 verdict has been recorded.

The historical validation receipts below retain their original commands,
revisions and outcomes; they are not a complete current-candidate verdict.

The preimplementation validation used `GITHUB_BASE_REF=main` and:

```powershell
& $Python -I -B $TrustedBootstrap --repo-root $RepoRoot --git-executable $Git `
  --base-commit 8a3c2d4b3e65b11e3e9fbe28eb96f16a655bfb24 `
  --head-commit 3d6f727ab66e65a28042f0350b69778f085126f5
```

Receipt: `passed`, validator exit 0, 370,520 ms, enforcement root
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.

The same command and pinned revisions validated the approved resolved-plan
correction before compiler work resumed: `passed`, validator exit 0, 414,808 ms,
with the same enforcement root.

The owner-approved PVC storage observation correction passed that same trusted
command before implementation: `passed`, validator exit 0, 396,883 ms, with the
same enforcement root. Focused JSON Schema checks also passed the required volume
name field's valid forms and length/grammar boundaries. Existing claim ownership
and writer-fencing requirements remain unchanged.

The same full trusted command passed over the subsequent renewal, readiness,
authority and engine-artifact changes: validator exit 0, 382,735 ms, with the same
enforcement root and pinned revisions plus the local amendments. The later Hub
default-resource correction passed `cargo fmt --all --check` and
`cargo clippy --locked -p spacesuit-runtime --all-targets -- -D warnings` (26.28 s).

The subsequent owner-approved Hub-read and complete-uninstall contract passed the
same full trusted command before implementation: validator exit 0, 382,895 ms,
with the same enforcement root and pinned revisions plus the local amendments.

The owner's single-installation-per-cluster correction passed that same command
before setup identity code changed: validator exit 0, 401,018 ms, with the same
enforcement root and pinned revisions. The fixed node profile path is retained;
no per-installation profile path or multi-installation tracking is introduced.

The owner's offline, in-place base-image replacement amendment passed the same
full trusted command before implementation: validator exit 0, 393,769 ms, with
the same enforcement root and pinned revisions plus the local amendments.

The removal of backup/restore from WP-026 passed the same full trusted command:
validator exit 0, 425,389 ms, with the same enforcement root and pinned revisions.
The initial check identified missing HLR-PLATFORM-011 and NFR-PLATFORM-REL-004
entries in the package's change list; those declarations were corrected. Focused
schema, trace and acceptance-anchor checks also passed. This scope amendment
added no runtime code or dependency.

The container-boundary amendment passed the same full trusted command before
implementation: validator exit 0, 379,589 ms, with the same enforcement root and
pinned revisions plus local amendments. A shortened requirement ID in a live-test
comment was corrected to the existing workspace requirement IDs. The focused
drift check reported a Windows decoding warning for unchanged
NFR-PLATFORM-OPS-004; an independent byte comparison confirmed it matches the base.

The plan's rollout sentence was reconciled with the existing offline, in-place
base-image replacement contract. Schema and trace checks passed. Full trusted
validation used the same base and enforcement root, with
`--head-commit db30ada195ab0d1ed6e3d367548c4c3ae06a5026` and that local plan amendment:
validator exit 0, 432,131 ms. This validates contract coherence; the installed
replacement-interruption and completion-replay assertions still need live evidence.

The packet fixture now proves drift cuts an established stream as well as fresh
connections. It does not establish Controller-owned normal stop, autonomous
monitor timing, useful Codex continuation under the fault, the complete mode and
policy-target matrix, sibling preservation or complete package acceptance.
