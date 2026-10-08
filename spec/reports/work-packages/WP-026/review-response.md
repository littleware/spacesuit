# WP-026 review analysis and amendment decisions

Date: 2026-10-07. Review baseline: `49973e00481731eed0edb571d9430a96e7c51bb6`.
This records the ongoing analysis and amendment decisions for the
[external PR review](https://github.com/littleware/spacesuit/pull/176#issuecomment-6048872059)
and revisits [R1–R6](review.md). Findings are assessed against source and the
canonical contracts. A proposed resolution is not a completed correction or
runtime proof. The owner subsequently directed autonomous completion, local k3d-only
automatic testing and strong mode in this package. The current decisions below
supersede older proposals in this chronological record. Production
implementation and G12 remain unapproved.

## Decisions and remaining proposals

Q1, Q3, Q4, Q5, Q6 and Q7 were approved by the owner on 2026-10-07 in this review
conversation. Q2 has a concrete researched draft. Q5 preserves existing
configuration, shares the projection/authentication implementation, maps live
declarations to exact cluster sources and makes host-to-PVC sync manual.
Reconnection preserves cluster bytes; upstream Codex renewal remains unchanged.
Q6 fixes the shared network-control and future provider-outer constraints below.
Q7 accepts kube-rs with a bounded continuing Tokio runtime confined to Kubernetes
effects/transport. The owner rejected the Q8 VM/human tiers and directed
autonomous completion: all cases run automatically on local k3d. Q9 retains
existing explicit capability rejections. Q10 now has concrete guard, channel,
authority, listener, admission and test contracts. This authorizes specification
completion; production entry still requires the package gates.

The comment's D1–D7 preserve the intended outcome: independently running cluster
work, shared key components, small backend harnesses, optional Hub, live cluster
inputs, and a credible path to the full strong sandbox. D5 permits deferral of
strong mode only with the necessary seams fixed now. These directions do not
by themselves prove a bootstrap, CNI, CSI or concurrent authentication mechanism.

The following records the current decisions, including the later Q8/Q10 direction. Approval of Q1
authorizes its draft boundary, requirement and test-intent corrections. It does
not activate interfaces, decide primary startup or authorize implementation.

| Decision | Recommended draft direction | Consequence and boundary |
|---|---|---|
| Q1 — shared code | Put the Controller executable/service, private admin types, registration, prepared launch/Fresh completion, setup sequence and Codex update orchestration in one shared runtime implementation. Keep the existing core `RuntimeBackend` port and generic Controller. Docker and Kubernetes implement physical effects. The CLI command layer uses the shared admin API. | One shared runtime crate plus the already proposed Kubernetes adapter; no second Controller, journal or setup implementation. Move/rename the concrete Docker service/admin/preparation types; keep genuinely Docker-specific realization, image build and engine effects in that adapter. |
| Q2 — primary startup | Defined for review in the [Q2 proposal](../../../work-packages/026-kubernetes-hosting/q2-primary-start.md): shared setup/admission, unchanged native Docker strong mechanics, a transient Kubernetes execution helper, the existing supervisor/tini, and one shared seccomp source resolved to OCI node profiles. | The trusted API-exec context has six fixed administrative capabilities; bootstrap and ordinary workload processes drop them. Protected static helper packaging, separate bootstrap UID, exact per-mode authority, fresh-start binding, detached spawn and file effects are specified. Linux mechanism checks passed; Kubernetes implementation/qualification is not claimed. No further feasibility package is needed to choose Q2's mechanism. Owner ratification and the remaining interface decisions still precede production implementation. |
| Q3 — control TLS | Approved: preserve Docker's Unix implementation; use simple mutual TLS in Kubernetes with static owner-provisioned material, fixed peer identities and finite operator-selected validity. No automatic 90-day rotation or service restart. | Hosting section 3, runtime-interface draft 6.1, K22, security/contract test intent and the affected diagram text now agree. Renewal may keep the CA and does not revoke old certificates; deliberate revocation removes old trust and proves old-key rejection. No CA service, enrolment store or hot-reload protocol is added. |
| Q4 — namespace identity | Approved: keep UID pinning and exact-name GET of both namespaces at Controller startup/admission, including background work with clients offline. | This baseline identity check applies to every Kubernetes installation. An administrator-provisioned ClusterRole/ClusterRoleBinding permits only the two Namespace reads; it reveals their metadata/status, adds no authority over their contents and requires no marker store. Runtime proof remains pending. |
| Q5 — source realization | Approved: existing configuration determines whether/how `auth.json` is shared. The [concrete source seam](#concrete-q5-design-resolve-the-source-share-the-projection-code) retains one projection/authentication implementation; only physical source binding and file/mount effects vary. | Map enabled live declarations to exact PVC/path bindings during private registration. Configured live sharing binds the same writable file across environments; other Codex-home state stays separate. Q2's file helper provides bounded inspection/seeding/manual refresh in one transient Pod. Reconnection never automatically uploads host bytes. Exact closed schema definitions and qualification remain T001/later work. |
| Q6 — strong-mode path | Approved: one network-control planning/admission implementation with an explicit baseline-isolation case and the unchanged strict strong-containment case. Pin provider-outer enforcement, the in-cluster Controller, Q2's closed bootstrap/strong lease, plan-owned DNS, constrained workload authority and continuous drift observation. | The [Q6 decision](#q6--approved-shared-network-control-and-provider-outer-enforcement) identifies current Docker-only compiler/listener restrictions and the amended v5 network contract. Q10 realizes one gateway/resolver policy Pod per strong environment, outside its primary, plus node and Pod guards; baseline adds none. Full strong proof requires qualified enforcement beyond ordinary NetworkPolicy. |
| Q7 — client dependency | Approved: use kube-rs, generated Kubernetes types and its exec/attach/forward support, with one continuing Tokio runtime inside each Kubernetes adapter/transport process. Preserve synchronous shared lifecycle APIs. | The [source-checked Q7 decision](#q7--approved-kubernetes-client-and-contained-async-runtime) identifies compatible candidates, features, dependency costs, stream ownership and retry/authentication constraints. No kube-runtime operator framework, resident kubectl or handwritten Kubernetes streaming SDK. No dependency has been added. |
| Q8 — automatic local verification | Owner-directed: all K01–K38 run automatically using local k3d, with real-client actions also automated. The VM/reference-environment and human-tier proposal is withdrawn. | [automation.md](../../../work-packages/026-kubernetes-hosting/automation.md) defines one server/two agents, bundled K3s networking, bounded upstream test storage and exact fencing proof. K28 alone adds a temporary one-server local k3d external target. Missing automation or proof is BLOCKED. No infrastructure is created in this amendment. |
| Q9 — default project settings | Retained under autonomous drafting direction: keep the explicit Kubernetes rejections and document the owner changes: `container.engine.host: deny`, `storage.workspace: volume`, `storage.codex_home: volume`, published image and cluster-resident/copy inputs. | `raw` is an explicit engine-authority request and cannot silently become `deny`; mapping container-local storage to a retained PVC would change ADR-024 semantics. Public configuration remains backend-neutral, while supported values differ. Agents cannot build/run containers in this baseline. |
| Q10 — strong network mode | Owner-directed in-scope delivery with the strongest selected design: independent node and Pod guards, policy service and outer NetworkPolicy; detailed in [SPEC-002](../../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md). | Private API-exec guard protocol, dedicated node/namespace authority, non-root policy service outside the strong pool, shared route/compiler semantics, fresh physical identities, fail-closed lease and K33–K38 are specified. Network v5/provider v3/runtime v7 support runtime-managed Kubernetes strong Fresh/start/restart while Docker keeps native enforcement. Implementation and qualification remain gated. |

### Existing authentication contract and source refresh

Ordinary shared RO/RW files remain in scope, including serialized writes from
two environments and explicit in-place host refresh of selected bytes. A shared
claim needs a qualified RWX driver when consumers run on different nodes.

The inspected upstream file writer at Codex commit
`f73a478c87a78a553f8009e6b26b44cc700c7f35` truncates and writes the existing file
in place. Its auth manager has an in-process refresh semaphore and handles
reused/revoked refresh-token failures. This supports the file-binding correction;
it does not establish a distributed refresh lock or safe independent host/Pod
writers. Qualification must pin the actual distributed Codex version.

Existing configuration owns authentication selection and live/copy behavior.
The owner explicitly reaffirmed this on 2026-10-07. For configured live sharing,
preserve current read/write behavior, including token refresh by upstream Codex.
When several environments select that source, they bind the same cluster file.
Their other Codex-home state remains separate. The proposed authentication
restriction is withdrawn. Q5 concerns source realization; it does not authorize
changes to authentication ownership, refresh behavior or Docker semantics.
Qualification must exercise the required shared-file behavior directly, with
failures reported against that requirement rather than weakening it.

### Exact amendment footprint

The proposed follow-on edits are confined to WP-026 and directly affected shared
contracts: host-control operations/runtime, internal configuration plan,
projections and network-control, plus their owning designs and contract tests.
Keep public project configuration and session wire semantics unchanged. Publish
closed variants, migration/consumer impact and conformance fingerprints with
the required interface revisions; do not use prose-only future revisions.

Specify owner-side Hub scaling/removal and one-shot administration while stopped,
including exclusive retained-store mounting and exact RBAC. Controller never
receives general system-namespace Pod creation or Hub-secret access. Specify
image-resolution/pull credentials, signed-image trust, Pod security mapping,
drain/fencing, bounded 384-MiB admin transfer and the baseline network rule/probe
matrix. These are missing parts of the same hosting contract, not separate
services or a second lifecycle system.

Expected later implementation footprint is one shared runtime crate, one new
Kubernetes provider crate, scoped manifests and focused tests. Primary image
startup changes are specified in the linked Q2 proposal and cannot replace the
accepted Docker strong mechanism implicitly. Q2 adds one transient static
execution helper, one credential-free binary-copy init container and a 16-MiB
read-only binary volume per primary Pod, using the existing supervisor/tini and
no new resident service. Separately, the proposed additional transient compute
for selected inputs/stopped services is one owner/Controller-authorized helper
at a time; no retained helper data, queue or service. Strong-mode policy
services are now part of WP-026 under Q10; implementation and qualification
remain required before activation.

No production code, dependency, deployed resource or helper is created during
this review correction. The protected ownership entries and integrity refresh
require the repository's separate trust review; their absence stays visible.

## Item-by-item analysis

### Q1 / A1 / A2 — shared runtime boundary

**Q1 accepted; A2's boundary and test-intent correction drafted; A1 only partly
addressed.** The owner approved one shared implementation of key behavior, with
physical infrastructure effects and transport in each backend. This now appears
in FR-BACKEND-KUBERNETES-002-LIFECYCLE, the hosting/module/system architecture,
ADR-027, package spec/plan/tasks, the contract testcase and K31. The guide now
cites the actual `RuntimeBackend` lifecycle port.

The existing trait has ten methods and no Fresh-create entry point. Therefore
sharing it alone would leave prepared launch/Fresh completion and updates in
`DockerRuntimeControllerService`. The accepted extraction includes those paths,
private admin types and setup orchestration. Provider crates depend on neutral
core contracts; the shared runtime composes their effects and the executable
selects adapters. Common CLI behavior uses the neutral admin API. No additional
process, store or change of data ownership is authorized by this correction.

K31 and TC-CON-BACKEND-KUBERNETES-001 now require common lifecycle/service cases
against both concrete backends and a structural responsibility/dependency
review. Docker regression alone cannot establish source sharing. These are
required test intents; no implementation or concrete-backend pass is claimed.

A1 remains open for the operation/envelope schema mapping and provider union.
The six-effect draft must not be treated as implementation-ready. Exact startup
effects depend on Q2; no exec-as-user/detached-exec portability is assumed.
Remaining review dispositions and SVG reconciliation follow the individual
decisions. The original review reports remain historical evidence.

Q1 drafting checks on 2026-10-07, in this worktree with local amendments:

| Exact command | Result |
|---|---|
| `python -I -B bin/spec-tools validate schema --profile agent` | PASS |
| `python -I -B bin/spec-tools validate traces --profile agent` | PASS |
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 5 valid, 13 rejected, 15 identity vectors, 32 required scenarios; zero live cases |
| `git diff --check` | PASS |

The commands used the existing repository virtual-environment interpreter.
Full trusted validation was not repeated during this bounded drafting step;
the previously recorded ownership/trust prerequisite remains unresolved. No
production code, Rust dependencies, deployed resources or runtime tests changed.
These checks were performed on local, uncommitted amendments; see the later
publication record for their PR status.

### Q2 initial proposal — withdrawn pending feasibility

The following was a discussion candidate, not an approved design. The owner's
strong-mode regression question prompted source review that found the concrete
capability/process-binding conflict documented below. Do not promote this
candidate into implementation requirements or infer feasibility from it.

The next owner decision is one shared managed primary entrypoint/supervisor in
the existing image for both backends. It replaces the idle command, performs
fixed trusted initialization and starts/reaps the existing SSH/app-server
children under the validated runtime identity. Controller lifecycle policy and
update decisions remain in the shared runtime, not in another scheduler.

Root operations also occur after startup: for example, Docker provider methods
deliver immutable Controller files and create/freeze Radio result directories
using root exec. A one-time init container cannot replace those operations or
modify the primary container's private root filesystem. The proposed realization
configures the primary for trusted root startup/API exec, while normal workload
children and owner exec run through the shared identity-dropping path. Kubernetes
API exec invokes fixed trusted helpers for Controller operations; this uses the
existing Controller authority, not a new root RPC listener or workload credential.
The exact bounded operations, identity/capability transitions and protection
from workload impersonation require specification and qualification.

Every new container instance starts with workload execution closed and requires
fresh Controller admission bound to that compute instance. Stale admission may
not reopen it. Existing default-allow work must not acquire a perpetual control
connection requirement; later strong-mode health/quiescence retains its distinct
external enforcement obligations. Define process failure/repair and restart
without automatic turn replay. A process supervisor cannot substitute for the
external network guard, especially for an explicitly allowed root workload.

Use the existing approved development seccomp profile as a node prerequisite,
verified by digest and exercised with real Codex `workspace-write`. Only nodes
with that qualified profile are eligible. Kubernetes `Localhost` profiles reside
on the node; missing profiles fail container creation. Do not silently select
`Unconfined` or claim runtime-default equivalence without evidence. Trusted root
startup also means this proposal cannot claim compatibility with Kubernetes
Pod Security `Restricted`; that standard requires non-root containers. Keep
bootstrap/admin capabilities distinct from workload capabilities and explicitly
map `none`, `direct-root`, `passwordless` and no-new-privileges before ratification.

Primary references: [Kubernetes security contexts](https://kubernetes.io/docs/tasks/configure-pod-container/security-context/),
[seccomp](https://kubernetes.io/docs/reference/node/seccomp/) and
[Pod Security Standards](https://kubernetes.io/docs/concepts/security/pod-security-standards/).
Q2 remains unapproved. Its mechanism and security evidence are not established
by Q1 approval or by the documentation checks above.

### Q2 follow-up — Docker strong-mode compatibility and evidence (prior analysis)

The proposal to replace both backends' primary startup was premature. Root
startup alone is not new to Docker strong mode: `create_primary_container`
already selects UID 0, drops ALL capabilities, sets no-new-privileges, disables
autonomous restart and binds stdin to the existing admission supervisor.
`ContainerConfig::is_bound_admission_supervisor` requires `/usr/bin/tini --`
and the exact supervisor command; `observe_admission_supervisor` requires only
those two processes and the closed resolver/status state before admission.
`ContainerHostConfig::is_restricted_networked_primary` rejects every added
capability. The image/supervisor identity is bound into the admission evidence.

The native host starts SSH and the app-server through Docker exec with an
explicit runtime user. UID selection is performed by the engine outside the
restricted primary's authority. A root supervisor inside the primary cannot
select an unrelated runtime UID with all capabilities dropped: Linux requires
`CAP_SETUID` (and corresponding group operations require `CAP_SETGID`) unless
the requested identity is already one of the process's allowed identities.
See the primary [setuid documentation](https://man7.org/linux/man-pages/man2/setuid.2.html)
and [capability definitions](https://man7.org/linux/man-pages/man7/capabilities.7.html).
Adding those capabilities and clearing them only in workload children would
change the authority model and existing inspection/evidence, even if a later
security review could establish containment. It is not an equivalent refactor.

The current supervisor has a three-second stdin lease. EOF, lease expiry or an
invalid/stale command exits it. The native heartbeat binds the admission permit,
policy-service health and periodic kernel/namespace/interface inspection.
Changing process supervision, stdin lifetime or automatic restart could alter
the verified shutdown and re-admission behavior. Independent namespace default
drop, native gateway/resolver, exact routes, temporary helper removal, credential
ordering and current admission remain necessary even when that lease fails.

Existing evidence is substantial and specific: WP-010 records actual Windows
allow/deny, repeat admission, stale-policy rejection, service-loss shutdown,
interface-change shutdown, retained restart and cleanup. The September 24
release checkpoint links the subsequent physical Apple Silicon/OrbStack retest.
Those results cover their recorded artifacts/cells; they do not prove an
unimplemented Kubernetes supervisor or a replacement Docker mechanism. No live
experiment, alternative-supervisor implementation or changed-image qualification
has been run for Q2. The broad final release matrix retains its recorded scope.

Disposition: retain Q1's shared orchestration/admin/service boundary, with
backend-specific process/admission realization. Preserve the Docker strong path
and its tests. The hosting design, plan and contract testcase now state this
explicitly. Only this WP-026 draft/report changed; `crates/` and `images/` have
no task diff. No current installation or running environment was touched.

Before selecting a Kubernetes alternative, a bounded feasibility screen must
establish the following with the existing image and upstream surfaces first:

| Question | Required evidence before choosing the mechanism |
|---|---|
| Privilege and execution | Exact bootstrap/admin/workload UID, GID and capability sets; real unprivileged commands; required root file operations; failed workload attempts to regain bootstrap or control authority |
| Process control | Exactly one real app-server and SSH service; correct exit, signal, child reaping and update/repair behavior without replaying a turn |
| Closed startup and restart | No project work or credentials before admission; container restart begins closed; stale compute/admission identities cannot reopen it |
| Control channel | Controller authenticity, bounded operations, no workload impersonation, correct disconnection/timeout behavior and no Kubernetes credential in the workload |
| Seccomp and inner sandbox | Exact node profile and real Codex workspace-write success; failed writes outside its authorized roots; missing/wrong profile refuses admission |
| Future strong authority | Bootstrap/process controls do not give the workload enforcement administration or another execution/network path; the later provider-outer contract has no ungoverned origin |

Default to no production code or custom probe. If existing surfaces cannot prove
an item, specify the smallest disposable probe and its file/process/storage/
cleanup bounds in the owning feasibility work before seeking execution approval.
Its result may qualify a candidate or reject it; it is not G12 or full strong
containment acceptance. Q2 remains open rather than a design awaiting a yes/no
approval based only on plausibility.

Follow-up validation: `python -I -B bin/spec-tools validate schema --profile agent`,
`python -I -B bin/spec-tools validate traces --profile agent` and `git diff --check`
passed. `git diff --name-only -- crates images` returned no paths. These are
draft consistency and unchanged-product checks, not runtime feasibility tests.

### Q2 resolution — researched mechanism, not deferred selection

The owner directed this task to define Q2 now. The
[concrete proposal](../../../work-packages/026-kubernetes-hosting/q2-primary-start.md)
supersedes the preceding recommendation to leave the mechanism to a later
feasibility screen. It defines the implementation and necessary trust/resource
changes for review; it does not activate the draft or broaden Docker authority.

Two research corrections matter. Kubernetes supports stdin/attach, including
`stdinOnce`, so a fresh-start, health-bound lease can be retained. The existing
seccomp file is a Moby conditional profile, while containerd's localhost loader
accepts OCI JSON; a byte-for-byte file copy is not equivalent. Q2 specifies one
authored profile and a deterministic resolution step instead of a second policy.

The six trusted capabilities, their removal before project code, immutable
static-helper mount, separate bootstrap identity, closed start/restart, process
detachment and explicit privilege-mode mapping are in the proposal. Native
Docker retains its engine operations, two-process strong bootstrap and current
tests. Q1 still owns the single setup/lifecycle/update implementation.

Linux checks used existing tools/images, not a new probe implementation. The
generic identity tests used `setpriv` from the existing Ubuntu image; the
existing Spacesuit image's BusyBox `setpriv` lacks the needed options. The real
Spacesuit sudo checks passed with the explicitly authorized SETUID/SETGID
bounding set and failed with no-new-privileges, matching the shared eligibility
rule. The capability-free root proc-fd check was denied. The proposed Rust
helper, its complete privileged file path and live Kubernetes remain untested.

The exact repeated Docker argument prefix for the generic transition checks was:

```powershell
$image = 'sha256:4fbb8e6a8395de5a7550b33509421a2bafbc0aab6c06ba2cef9ebffbc7092d90'
$base = @('run','--rm','--pull=never','--label','spacesuit.research=q2-20261008',
  '--network','none','--read-only','--memory','67108864','--pids-limit','32',
  '--cpus','0.25','--cap-drop','ALL','--security-opt','no-new-privileges',
  '--user','0:0','--entrypoint','/usr/bin/setpriv')
$caps = @('--cap-add','SETUID','--cap-add','SETGID','--cap-add','SETPCAP')
$drop = @('--clear-groups','--bounding-set=-all','--inh-caps=-all',
  '--ambient-caps=-all','--no-new-privs')
docker @base --name spacesuit-q2-no-capability-identity-switch $image --reuid=1000 --regid=1000 --clear-groups /usr/bin/true
docker @base @caps --name spacesuit-q2-nonroot-with-no-retained-capabilities $image --reuid=1000 --regid=1000 @drop /usr/bin/setpriv --dump
docker @base @caps --name spacesuit-q2-root-with-no-retained-capabilities $image --reuid=0 --regid=0 @drop /usr/bin/setpriv --dump
docker @base @caps --name spacesuit-q2-nonroot-cannot-return-to-root $image --reuid=1000 --regid=1000 @drop /usr/bin/setpriv --reuid=0 --regid=0 --clear-groups /usr/bin/true
```

Exit codes were respectively 127, 0, 0 and 127, all expected. A bounded additional
instance used the same image/options and three capabilities, `--detach --rm`,
name `spacesuit-q2-exec-credential-boundary-20261008`, and the command
`setpriv --reuid=65532 --regid=65532 --clear-groups --bounding-set=-all --inh-caps=-all --ambient-caps=-all --no-new-privs /usr/bin/sleep 45`.
These exact exec commands checked the stored-OCI/final-process distinction:

```powershell
$name = 'spacesuit-q2-exec-credential-boundary-20261008'
docker exec $name /usr/bin/cat /proc/1/status
docker exec $name /usr/bin/cat /proc/self/status
docker exec $name /usr/bin/setpriv --reuid=1000 --regid=1000 @drop /usr/bin/cat /proc/self/status
docker exec $name /usr/bin/setpriv --reuid=0 --regid=0 @drop /usr/bin/readlink /proc/1/fd/0
```

PID 1 and the workload child had all five capability sets zero. Fresh engine
exec had mask `0x1c0` (SETUID/SETGID/SETPCAP); the final proc-fd command exited 1.
The remaining instance was removed by exact container ID after verifying its
task label. The sudo commands used the same resource/network/read-only limits,
`--tmpfs /run:rw,nosuid,nodev,noexec,size=1048576 --cap-drop ALL --cap-add SETUID --cap-add SETGID --user 1000:1000 --entrypoint /usr/bin/sudo`,
the Spacesuit image ID recorded in the proposal and `-n /usr/bin/id`. Without
no-new-privileges it exited 0; adding `--security-opt no-new-privileges` made it
exit 1. No image was pulled/built and no Kubernetes object was changed.

Cleanup command `docker ps -a --filter label=spacesuit.research=q2-20261008 --format '{{.ID}} {{.Status}}'`
returned no containers. Only concise observations/commands are retained here.

Q2 drafting validation on 2026-10-07 passed:

- `python -I -B bin/spec-tools validate schema --profile agent`.
- `python -I -B bin/spec-tools validate traces --profile agent`.
- `git diff --check`.
- All six relative Markdown links in the Q2 proposal, report, plan and hosting
  design resolved locally.
- `git diff --name-only -- crates images` returned no paths.

The repository virtual-environment interpreter was used. Full trusted validation
was not repeated during this bounded decision draft; the previously recorded
ownership/trust prerequisites remain unresolved. No new runtime acceptance or
gate claim follows from these checks. These checks preceded publication of
the Q1/Q2/review amendments; individual decision status remains as stated above.

### Q3 — approved simple Hub-to-Controller TLS

On 2026-10-07 the owner selected the existing Docker implementation and mutual
TLS for Kubernetes, rejected automatic 90-day rotation especially when it
interrupts work, and requested a simple secure design. The owner then moved the
discussion to Q4. This ratifies Q3's draft direction, not production entry.

**Approved boundary:** retain the two existing Pods and their separate state.
Use the existing bounded control request/response over a private TLS 1.3 stream,
with a dedicated CA for this installation, mandatory mutual certificate
authentication and fixed peer identities. Native Docker keeps its Unix socket.
The transport belongs with Q1's shared runtime; it adds no service or store.

The current source protects local control by mounting its socket only into Hub
and Controller (`server.rs`, `serve`, mode 0666 in a 0711 directory); its frames
are length-prefixed JSON, bounded to 1 MiB by `runtime_control/wire.rs`. They
contain no separate transport authentication, and Controller has no caller
certificate-enrolment store. TLS supplies the new network peer authentication.
Existing Hub user/project authorization and the Controller's closed operations,
target validation, quotas and lifecycle checks remain necessary. The owner-only
admin endpoint stays on its separate local Unix socket; TLS never exposes the
384-MiB prepared-input/admin protocol.

Use the existing two Secret references. Each Secret holds that process's leaf
certificate/private key and the one current CA certificate. The CA private key
stays with the owner, outside both Pods. No system trust roots, Kubernetes API
CA, other installation CA or project-selected trust/endpoint is accepted.
The server identity is the existing destination
`spacesuit-runtime-controller.<systemNamespace.name>.svc`; the client identity
is `spacesuit-radio-hub.<systemNamespace.name>.svc`. The latter is a certificate
identity, not a request for another Service or DNS lookup. Require the appropriate
serverAuth/clientAuth usage, valid chain and validity period, and the exact
expected DNS SAN; do not allow wildcard or common-name-only identities.

Use the repository's existing rustls/webpki dependency family. The standard
client-certificate verifier checks trusted chains and usage; the Controller
must additionally check the fixed client name before reading any control frame.
Use the library's name verifier rather than handwritten certificate/name
matching. Disable anonymous clients, plaintext fallback, early data and session
resumption on this low-volume control link. Preserve one request/reply per
connection and the existing operation semantics; bound TLS handshakes and frame
reads within the transport budget. Certificate expiry is checked before a new
request is admitted; an operation already durably admitted follows the current
recovery contract rather than being silently replayed or rolled back.

Load one coherent Secret generation at process startup; verify the keypair and
configuration before enabling the TLS endpoint. A projected Secret update alone
does not change a running process's accepted trust. Keep the existing read-only
directory mounts, with no subPath pinning, and report public certificate expiry
without returning key/certificate content in ordinary diagnostics. Validity is
finite and selected by the operator. There is no product-imposed 90-day cap,
automatic renewal/rotation or rotation-driven restart. Invalid or expired
material makes the TLS endpoint unavailable without restarting Controller,
stopping healthy environments or disabling its local administration/lifecycle.

Routine renewal keeps the installation CA: the owner prepares and verifies a
successor leaf certificate, replaces the relevant Secret and deliberately
restarts the affected service at a chosen maintenance time. Verify its public
fingerprint and an actual control request. The predecessor remains trusted
until expiry; this operation does not promise revocation.

Deliberate revocation is a distinct maintenance operation. Quiesce the control
path, stop Hub/Controller and prove old processes/connections ended; uncertainty
requires normal fencing. Replace the CA and both leaf keypairs, remove old trust,
then restart from retained state. Verify new peers and a real control request,
and prove both old credentials are rejected before dispatch. An incomplete
cutover fails closed; never restore compromised trust as fallback. A dedicated
installation CA is offline provisioning material, not a new running service.

Replacing leaf keys under the same still-trusted CA does **not** revoke the old
certificates. Restart alone closes sessions, not credential authority. Replacing
the link CA and both leaf credentials gives this small two-peer link a concrete
revocation mechanism without a caller database, CRL service or reload protocol.
No 60-second revocation promise remains: completion requires observed cutover,
and failure is visible. No transparent/zero-downtime rotation is claimed.

The maintenance window temporarily interrupts Hub delivery and remote lifecycle
control. Retained state is preserved. Default-allow environment work should not
depend on this TLS stream; future strong environments obey their existing
fail-closed lease when the Controller restarts, so uninterrupted strong work is
not promised. Ordinary Hub stop/start must not require Controller restart; its
exact owner-side lifecycle/RBAC mapping remains the H2 amendment.

The direct edits now reconcile hosting section 3, K22, security/contract test
intent, the threat model, runtime-interface draft 6.1 and the two affected SVG
text blocks. Plan/spec/tasks and ADR-027 record the decision. They require proof
of the real private link, denied wrong peers/admin operations, cutover/old-key
rejection, expiry, bounded
handshake failure, retained-state recovery and Docker transport regression.
No live TLS test or runtime implementation is claimed by these draft amendments.

Primary references checked against rustls 0.23.43 / webpki 0.103.15, matching
the existing lockfile: [rustls client verification](https://docs.rs/rustls/latest/rustls/server/struct.WebPkiClientVerifier.html),
[webpki certificate and name verification](https://docs.rs/rustls-webpki/latest/webpki/struct.EndEntityCert.html),
[rustls session-resumption and early-data controls](https://docs.rs/rustls/0.23.43/rustls/server/struct.ServerConfig.html).
[Kubernetes Secret projection](https://kubernetes.io/docs/concepts/configuration/secret/)
is eventually consistent; it is not a process trust-reload or cutover receipt.

## PR publication checks — 2026-10-07

The owner directed these accumulated Q1/Q2/review amendments into draft PR
#176 and requested Q3 next. All changed files are authored material under
`spec/`; product code, images, dependencies and protected enforcement files are
unchanged. The SVGs retain their complete content and are explicitly marked in
the reading guide as awaiting reconciliation of the individual decisions.

| Exact command/check | Result |
|---|---|
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 5 valid, 13 rejected, 15 identity vectors, 32 required scenarios, zero live cases |
| `python -I -B bin/spec-tools validate schema --profile agent` | PASS |
| `python -I -B bin/spec-tools validate traces --profile agent` | PASS |
| `python -I -B bin/spec-tools validate interfaces --profile agent` with `GITHUB_BASE_REF=main` | Initially failed because the file-binding clarification lacked a version increment; PASS after recording the schema-compatible clarification as 3.0.1 |
| `python -I -B bin/spec-tools validate codeowners --profile agent` | FAIL: exactly the two provider ownership rules already listed in plan.md |
| Exact-base extracted trust bootstrap, invocation below | FAIL: accepted enforcement root verified; validator exited 1 after 318.722 seconds; this run preceded the 3.0.1 version correction |
| `git diff --check` | PASS |

The virtual-environment interpreter and previously extracted trusted bootstrap
were reused. Private machine paths are represented by their roles below:

```text
python -I -B <base-extracted-bootstrap> --repo-root <task-checkout> --git-executable <trusted-physical-git> --base-commit bd319daa553f6fbd47fc657f3cdf11dbc23304c7 --head-commit 49973e00481731eed0edb571d9430a96e7c51bb6
```

The invocation includes the local amendments. Its verified enforcement root was
`sha256:0a88db4ea3999118e9b91c39a9fa4c047307d1fac0360725a6e23d2ddb81a80a`.
Full trusted validation is not passing and was not repeated after the patch
version correction: the protected ownership/trust-review prerequisite is still
open. No gate, runtime qualification or completion of all review findings was
claimed. Q3 was still open at that publication; its later approval is recorded
above. The remaining shared-contract decisions remain review work.

### Q4 — approved namespace identity check

The owner approved retaining namespace UID binding and the Controller's two
exact Namespace reads on 2026-10-07, then moved the discussion to Q5. This
identity check protects all Kubernetes installations, including default-allow
networking; it is not proof of strong-network enforcement. Kubernetes gives a newly created object a new UID;
deleting and recreating a namespace with the same name must not silently select
that replacement as the old installation.

Use an administrator-provisioned ClusterRole and ClusterRoleBinding for the
Controller service account, with core resource `namespaces`, verb `get`, and
`resourceNames` containing only the configured system and workload names.
Namespaces are cluster-scoped; a namespaced RoleBinding cannot confer this read.
The grant adds no namespace list/watch/write/delete and no access to Secrets,
Pods or PVC contents. Kubernetes necessarily returns the two Namespace objects,
including their labels/annotations/status; it does not offer a UID-field-only
RBAC permission. No marker ConfigMap, second store or background component is
needed; compare against the UIDs already in the installation/profile.

At Controller startup and before admitting new effects, perform authenticated
exact-name reads of both namespaces and compare their UIDs. A mismatch is
`K8S_TARGET_MISMATCH`; denied/unavailable reads remain permission/uncertainty
failures, not proof of a match. No automatic adoption or re-binding is allowed.
Default-allow work already running is not stopped solely because observation
is temporarily unavailable; new effects remain blocked until checks pass.

Keep per-object UID/resourceVersion preconditions and reconciliation. A prior
Namespace GET is not an atomic lock spanning a later create. Qualification must
inject namespace replacement between observation and mutation, recheck before
credential/workload admission, and preserve uncertain effects for exact owner
reconciliation. Namespace UID checking is not a replacement for execution or
storage fencing. The draft's K02 already includes recreated system/workload
namespaces and denied/unavailable reads; these remain unexecuted test intent.

Primary references: [Kubernetes object UIDs](https://kubernetes.io/docs/concepts/overview/working-with-objects/names/#uids)
and [RBAC resource-name restrictions](https://kubernetes.io/docs/reference/access-authn-authz/rbac/#referring-to-resources).
Hosting sections 3/5, FR-001, ADR-027, the threat model, contract/security test
intent, K02/K14, package records and the two affected SVG review blocks now
record the approved decision. K14's stale workload-only positive read and its
ambiguous system-namespace-read denial are corrected: both Namespace objects
are readable; system-namespace contents remain denied. Q4 adds no source-code,
schema, store, service or deployed resource. Its runtime checks remain unrun.

## Q3 amendment checks — 2026-10-07

The approved Q3 amendment and Q4 discussion proposal were prepared for the
owner-directed update of draft PR #176. Fourteen authored files changed:

- `spec/modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md`
- `spec/modules/backend-kubernetes/security/TM-BACKEND-KUBERNETES-001.md`
- `spec/modules/backend-kubernetes/testcases/contract/TC-CON-BACKEND-KUBERNETES-001.md`
- `spec/modules/backend-kubernetes/testcases/security/TC-SEC-BACKEND-KUBERNETES-001.md`
- `spec/system/interfaces/host-control/IFC-HOST-CONTROL-RUNTIME-002.md`
- `spec/system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md`
- `spec/system/architecture/adr/ADR-027.md`
- `spec/work-packages/026-kubernetes-hosting/acceptance.md`
- `spec/work-packages/026-kubernetes-hosting/architecture.md`
- `spec/work-packages/026-kubernetes-hosting/architecture.svg`
- `spec/work-packages/026-kubernetes-hosting/plan.md`
- `spec/work-packages/026-kubernetes-hosting/spec.md`
- `spec/work-packages/026-kubernetes-hosting/tasks.md`
- `spec/reports/work-packages/WP-026/review-response.md`

The interface validator also found that the earlier logical-ID correction in
the newly committed provider draft was a compatibility change against its
initial v1 revision. Its existing schema is unchanged by Q3; draft v2 and the
compatibility note now record that correction. There is no deployed provider
data or compatibility decoder to migrate. Runtime-interface 6.1 adds the
optional transport binding without changing control frames or operations.

| Exact command/check | Result |
|---|---|
| `python -I -B bin/spec-tools validate schema --profile agent` | PASS after the interface version correction |
| `python -I -B bin/spec-tools validate traces --profile agent` | PASS after the interface version correction |
| `python -I -B bin/spec-tools validate interfaces --profile agent` with `GITHUB_BASE_REF=main` | PASS after recording provider draft v2 |
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 5 valid, 13 rejected, 15 identity vectors, 32 required scenarios; zero live cases |
| Exact-base extracted trust bootstrap, invocation below | FAIL: accepted enforcement root verified; validator exited 1 after 318.122 seconds |
| `git diff --check` | PASS |
| `git diff --name-only -- crates images Cargo.toml Cargo.lock` | No product, image or dependency changes |
| Relative Markdown-link check over the changed files | PASS: 48 links, none missing |

The repository virtual-environment interpreter and the existing extracted
bootstrap were reused. The full run included these local amendments after
both interface version corrections:

```text
python -I -B <base-extracted-bootstrap> --repo-root <task-checkout> --git-executable <trusted-physical-git> --base-commit bd319daa553f6fbd47fc657f3cdf11dbc23304c7 --head-commit f897421b2702e30a1e1552d1069b797d5cf721d1
```

The verified enforcement root remains
`sha256:0a88db4ea3999118e9b91c39a9fa4c047307d1fac0360725a6e23d2ddb81a80a`.
The bootstrap receipt does not expose individual validator diagnostics; it
does not establish that the two previously confirmed missing CODEOWNERS rules
are its only failures. The protected ownership/trust-review prerequisite in
plan.md is still unresolved. No enforcement tool, policy or trust anchor changed.

An in-memory XML comparison against `git show HEAD:spec/work-packages/026-kubernetes-hosting/architecture.svg`
confirmed all 197 current text blocks remain, with text changes confined to
`k8s-text-0161` and `k8s-text-0197`. Element geometry, IDs and links are unchanged;
the replacement lines fit their prior measured width bounds. The affected
authority panel was rendered with the bundled SVG renderer and visually checked:
no clipping or overlap. Its single generated PNG stays ignored and uncommitted.

No live Kubernetes/TLS qualification was run. Remaining owner decisions, exact
shared-contract amendments, full trusted validation and the package's runtime
acceptance still precede production entry. No gate or deployment is claimed.

## Q5 — approved shared source binding and manual host refresh

The owner accepted Q5 on 2026-10-07 after confirming that host-to-PVC sync is
manual, that existing live mounts see the updated files, and that upstream
Codex renewal inside the cluster remains unchanged. Q6 was the next individual
decision. This records design approval, not implementation or interface activation.

Existing configuration already decides whether/how `auth.json` is shared.
Preserve that behavior, including shared live-file and upstream refresh behavior
when selected. Q5 designs cluster backing for the existing selected sources;
it does not introduce an authentication choice or another sharing setting.

The shared projection compiler/materializer owns selection, target validation,
file permissions, live/copy behavior and refresh semantics. Provider effects
supply only the physical source binding and bounded file operations: Docker
binds the selected host file; Kubernetes binds its selected PVC-backed file.
Keep one authentication implementation and a small typed source/effect seam.

### Selected declaration boundary

Use one private mapping document in the existing owner registration flow. Each
entry selects an enabled live declaration by its existing mechanism and ID,
then names a workload-namespace PVC and relative path. The eligible mechanisms
are live RO, live RW and Codex authentication with live delivery. Copy/generated
or disabled declarations cannot acquire live access through this mapping.
Registration obtains and pins observed
namespace/claim UIDs against the selected installation. Derive target and access
from the accepted project plan; the mapping cannot override them or add targets.
The internal `ClusterInputBinding` retains its pinned identities and file/type/
access facts. Existing registrations never adopt replacement claims silently.
The approved boundary must be expressed in a closed owner input schema/selector
during T001, before implementation.

Several inputs/projects may explicitly select the same claim and file. One
shared claim can cover the common case; a claim per input is unnecessary.
Cross-node writable sharing requires qualified RWX CSI support and a typed
storage failure when unavailable. Enforce RO in the actual mount, not merely a
PV access-mode label. Workspace and Codex-home claims remain private; the exact
selected authentication file is the existing deliberate shared-file exception.

The review's installation-level host-home replacement claim simplifies only
that source base. Existing configuration also supports project-relative and
absolute sources, while official Codex auth may use a selected `CODEX_HOME`.
Those require additional mapping rules under the mirror proposal. Explicit
source selection preserves current project configuration and all supported
source bases without implicitly uploading or mounting a whole home.

For example, an existing shared-settings declaration can select
`shared-inputs/config/settings.json`; a live tools directory can select
`shared-inputs/tools/project-a`. Their target/access still comes from the project.
These are explanatory selections, not an added schema or created claim.

### Source preparation and host refresh

Use one transient trusted helper Pod per serialized source operation in the
workload namespace: the system-namespace Controller cannot mount that claim.
The helper has no API token, listener or retained state. Reuse the selected
trusted product binaries and bounded file-transfer rules, check exact Pod/claim
identity and remove the helper by UID. Exact grants/limits and failure handling
must be authored during T001; no resident service or extra store is proposed.

Before mounting a workload file, verify an existing regular file or seed it
only under explicit owner selection. Validate traversal, type and permissions;
a missing file cannot silently become a directory. Mount only the selected
file/directory using `subPath` and preserve INV-2/INV-4 file-object semantics.

Host refresh is explicit and one-way into that selected cluster source. Capture
only selected bytes privately and preserve the bound file object during refresh.
Do not automatically copy cluster updates back to the laptop or reapply an old
host seed on later launch. In-place visibility does not promise transactional
multi-writer updates. Preserve the existing stable-capture and explicit-refresh
rules; uncertain/partial refresh is a visible failure, not a completion claim.

### Shared Codex authentication is required

D7 includes shared continuously refreshed authentication tokens. Existing
configuration is the authority: environments selecting the same live
authentication source bind the same exact `auth.json` read/write, including
upstream refresh/write-back. Preserve the current authentication interface,
selected-file scope, permissions and copy-versus-live meaning. This package
realizes that existing behavior on cluster storage; it adds no auth broker,
token-refresh service or replacement login model.

K16 must prove two simultaneously running environments use that same file,
observe actual upstream refresh writes, and continue real work with the native
client offline. Their remaining Codex homes, workspaces and histories stay
separate. Host refresh updates the selected cluster source through the approved
source operation; it does not convert a live binding into per-environment copies.
Failure to prove the required behavior is a failed/blocked qualification case.

Required later proof covers two environments sharing an ordinary RW file,
in-place host refresh, missing-file/type checks, wrong claim UID, unavailable
RWX, exact source isolation, helper failure/cleanup and real upstream login/
refresh with native clients offline. No live source/credential was accessed and
no cluster/auth operation was performed during this research.

Kubernetes primary references: [access modes](https://kubernetes.io/docs/concepts/storage/persistent-volumes/#access-modes)
and [selected subpaths](https://kubernetes.io/docs/concepts/storage/volumes/#using-subpath).

## Q4 amendment checks — 2026-10-07

The owner-approved Q4 amendment and pending Q5 proposal update these thirteen
authored files for draft PR #176:

- `spec/modules/backend-kubernetes/requirements/fr/FR-BACKEND-KUBERNETES-001-INSTALL.md`
- `spec/modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md`
- `spec/modules/backend-kubernetes/security/TM-BACKEND-KUBERNETES-001.md`
- `spec/modules/backend-kubernetes/testcases/contract/TC-CON-BACKEND-KUBERNETES-001.md`
- `spec/modules/backend-kubernetes/testcases/security/TC-SEC-BACKEND-KUBERNETES-001.md`
- `spec/system/architecture/adr/ADR-027.md`
- `spec/work-packages/026-kubernetes-hosting/acceptance.md`
- `spec/work-packages/026-kubernetes-hosting/architecture.md`
- `spec/work-packages/026-kubernetes-hosting/architecture.svg`
- `spec/work-packages/026-kubernetes-hosting/plan.md`
- `spec/work-packages/026-kubernetes-hosting/spec.md`
- `spec/work-packages/026-kubernetes-hosting/tasks.md`
- `spec/reports/work-packages/WP-026/review-response.md`

| Exact command/check | Result |
|---|---|
| `python -I -B bin/spec-tools validate schema --profile agent` | PASS |
| `python -I -B bin/spec-tools validate traces --profile agent` | PASS |
| `python -I -B bin/spec-tools validate interfaces --profile agent` with `GITHUB_BASE_REF=main` | PASS; Q4 changes no interface/schema |
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 5 valid, 13 rejected, 15 identity vectors, 32 required scenarios; zero live cases |
| Exact-base extracted trust bootstrap, invocation below | FAIL: accepted enforcement root verified; validator exited 1 after 316.062 seconds |
| `git diff --check` | PASS |
| `git diff --name-only -- crates images Cargo.toml Cargo.lock` | No product, image or dependency changes |
| Relative Markdown-link check over changed files | PASS: 48 links, none missing |

The existing repository interpreter and base-extracted bootstrap were reused
with Q4's local amendments and the Q5 proposal:

```text
python -I -B <base-extracted-bootstrap> --repo-root <task-checkout> --git-executable <trusted-physical-git> --base-commit bd319daa553f6fbd47fc657f3cdf11dbc23304c7 --head-commit 25bfb7a4947acf36b6dcd64a0f60023c0dd429a6
```

The accepted root verified as
`sha256:0a88db4ea3999118e9b91c39a9fa4c047307d1fac0360725a6e23d2ddb81a80a`.
The receipt contains no individual validator diagnostics. The two previously
confirmed protected ownership rules and their trust review remain pending;
they are not asserted to be the full run's only failures. No enforcement tool,
policy or trust anchor changed.

XML comparison against the current `HEAD` SVG confirmed 197 text blocks remain,
with changes only to `k8s-text-0141` and `k8s-text-0366`, plus accessible
description wording. Geometry, IDs and links are unchanged; replacement lines
fit their previous width bounds. Both affected panels were rendered with the
bundled SVG renderer and visually checked without clipping/overlap. The two
generated PNGs remain ignored and uncommitted.

No live namespace, TLS, storage or authentication test ran. Q5's source-declaration
decision, remaining contract amendments, trusted validation and full runtime
qualification remain outstanding; this revision claims no gate or deployment.

### Owner correction: preserve existing authentication configuration

The owner explicitly rejected changing authentication semantics. The correction
updates this report, FR-003, hosting section 6, security test intent and K16:
existing configuration remains authoritative, and the shared projection code
retains one implementation across backends. Only physical source/effect realization
differs. No product code, schema, dependency or deployed resource changed.

Focused checks after this correction passed: `python -I -B bin/spec-tools validate schema --profile agent`,
`python -I -B bin/spec-tools validate traces --profile agent`,
`python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check`
(5 valid, 13 rejected, 15 identity vectors, 32 scenarios; zero live cases),
and `git diff --check`. The full trusted run immediately above preceded this
bounded correction and remains failed; no new full-validation or runtime pass
is claimed. The concrete source seam proposed below still requires its reviewed
interface amendment and runtime qualification.

### Concrete Q5 design: resolve the source, share the projection code

The owner accepted this implementation boundary for the existing requirements.
It does not add a sharing switch, change a project declaration, activate a new
interface version or authorize production implementation.

The current source shows the exact extraction required:

| Existing implementation | Keep shared | Narrow change |
|---|---|---|
| `crates/spacesuit-core/src/projections/compile.rs`: `derive`, `resolve_authentication`, `validate_prepared_projections` | Enabled selection, delivery mode, dedicated auth target, normalized target claims and validation against the accepted configuration/plan | Separate logical source selection from native path resolution. Validate the selected source variant instead of requiring every mount to pass `has_valid_engine_source` |
| `crates/spacesuit-core/src/projections/contract.rs`: `AuthenticationIntent`, `ProjectionMount` | Projection identity, plan/target binding, target path and access | Replace the mandatory native `PathBuf` source with a closed private source reference: a host path or an opaque provider binding. Kubernetes claim structures stay in the Kubernetes adapter |
| `crates/spacesuit-core/src/projections/prepare.rs` and `source.rs` | One preparation flow; bounded file inspection/capture, authentication warnings, copy snapshots, file/type/permission checks and redaction | Resolve/inspect the selected physical source through the source port; reuse the shared filesystem routines where that source is accessible |
| `crates/spacesuit-provider-docker/src/project.rs`: `capture_authentication` | Only configured copy delivery captures a snapshot; configured live delivery stays a mount | Move the existing branch into Q1's shared prepared-project path, with unchanged behavior |
| `crates/spacesuit-provider-docker/src/runtime_control.rs`: authentication maintenance | Journal, generation/recovery decisions, selected app-server stop/start, route restoration and copy publication decisions | Include this existing orchestration in Q1's shared runtime extraction; adapters perform the existing process/file effects |
| `crates/spacesuit-provider-docker/src/provider.rs`: `projection_mount_argument` | Accepted target and access arrive from the shared prepared result | Docker retains its exact host bind rendering. Kubernetes renders the verified PVC plus selected `subPath` and actual mount RO/RW setting |

There is one source resolution/inspection port alongside the physical file and
mount effects already required by Q1/Q2. It consumes an accepted declaration
selection and returns a verified private source reference, observed file/type
facts and source identity, or the existing typed failure. It cannot select a
different mechanism, add a target, change access or return executable project
code. Do not introduce a generic remote-filesystem abstraction, separate auth
adapter or duplicate projection compiler. A provider handle is a reference to
already admitted private registration data, never authority by itself.

The shared compiler retains the configured source selector until physical
resolution is needed. Docker resolves native home, project and absolute bases
as today. Kubernetes resolves a live declaration through its registered mapping;
it must not call `official_codex_home()` inside the Controller and accidentally
select the Controller's home or require the registering laptop to be online.
Native copied inputs and explicit host refresh still resolve their selected
native sources through the existing code. The proposed ordinary provider-live
source variant and private prepared-mount representation need the scoped major
projection-interface amendment already listed in plan.md. Dedicated auth live
bindings continue to use the existing opaque authentication binding semantics.

For example, two projects may map their existing live-auth declaration IDs to
claim `shared-inputs`, path `codex/auth.json`. Both workloads then mount that
same file at their independently validated Codex-auth targets. Their remaining
Codex homes use their private claims. The registration lookup is project/plan
bound, but the storage lookup uses the pinned namespace UID, claim UID and
normalized selected path; it is not made environment-specific. Each realized
mount must also satisfy the existing file-object binding and verification rules.
Different declaration IDs can resolve to the same physical source. A later change of
claim/path never silently rebinds an already running environment.

Only the exact selected file or directory is exposed to a workload. Claim/path
metadata remains private; no credential bytes or credential-content digest is
added to public plans, status, logs or receipts. Preserve the dedicated auth
target's ownership and `0600` requirement. Incompatible ownership/storage is a
visible binding failure, not permission to loosen the mode or expose a parent.
The shared source's ownership cannot be silently changed while other registered
consumers rely on it. Qualified RWX storage provides cross-node sharing when
requested; mounting each environment's own copy cannot satisfy this case.

### Cluster preparation and explicit host refresh

Kubernetes needs filesystem access before a file `subPath` can be mounted and
while no consuming environment exists. Reuse Q2's trusted static file helper
and shared validation routines in one transient helper Pod in the bound workload
namespace. This is the already proposed source helper, not a second executable
or a resident service. It runs one admitted inspect/seed/refresh operation via
private API streaming, mounts only its selected source claim, has no API token
or listener, and exits. Source claims are owner-selected inputs; the helper does
not provision a whole-home mirror or claim per declaration.

Controller orchestration admits the operation through its existing journal and
quotas, pins the helper Pod/claim identities, applies the existing byte/deadline
bounds and removes only that helper by UID. Auth capture retains its current
16-MiB bound; the existing 384-MiB admin-frame bound does not raise it. Shared
descriptor-relative file handling rejects traversal, symlink substitution,
wrong type and unsafe ownership. Observe both namespace and claim identity
again before workload creation; a missing file fails explicitly instead of
being auto-created as a directory by mount preparation. Actual mounted-source
checks and fresh admission still precede workload code.

An existing cluster source can be registered without reading a laptop source.
Initial host seeding and subsequent host refresh are explicit owner operations
on the admitted binding. Capture only the selected native source through the
common bounded capture code, then transfer its opaque bytes over the existing
private admin path to the helper. No new persistent upload store is needed.
For an already bound live file, write through the opened selected file object;
do not publish by renaming a new inode over the path. Creation is allowed only
for an explicitly selected initial seed, before consumers are admitted.

This operation updates the cluster source. It does not switch the configured
projection to copy delivery, invoke another login flow or take ownership of
upstream token renewal. Ordinary launch/start never reapplies a host seed.
Cluster writes are not automatically copied to the laptop. Existing explicit
authentication maintenance keeps its shared process-generation and recovery
behavior; source refresh alone does not introduce a restart of every consumer.
Multiple writers retain the existing ordinary shared-file semantics: a helper
lock does not claim to serialize upstream Codex processes. A partial write or
uncertain reply remains a visible failed/uncertain operation; recovery must not
blindly replay an old seed over a file that Codex has since refreshed.

### Required parity proof and drafting scope

K16/K31 must exercise the same accepted configurations against both providers:
disabled authentication, live shared authentication and copy authentication;
ordinary live RO/RW files and directories; unavailable/unsafe selected sources;
and copy refresh retaining the prior snapshot or none. Add the Kubernetes
realization checks: two concurrent environments, including different nodes in
the RWX cell, share the selected auth file and observe actual upstream refresh;
other Codex-home files remain independent; native clients can disconnect;
explicit host refresh reaches existing mounts; changed claim UID, incompatible
ownership and helper interruption fail visibly. Shared-code review must verify
that the Kubernetes adapter contains no second mode-selection, target-policy or
authentication-maintenance implementation. No live result is claimed here.

This elaboration changes this report and clarifies the private-claim scope in
hosting section 7. It creates no code, schema, dependency, Pod, volume or probe.
The source registration document and exact closed source-port definitions remain
required Q5 contract work; design approval does not silently activate them.

Drafting checks for this two-file elaboration passed:
`python -I -B bin/spec-tools validate schema --profile agent`,
`python -I -B bin/spec-tools validate traces --profile agent`,
`python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check`
(5 valid, 13 rejected, 15 identity vectors, 32 scenarios; zero live cases),
and `git diff --check`. The earlier full trusted failure remains unresolved;
this bounded proposal did not rerun or replace that result. No interface schema
or product code changed, and no Kubernetes storage/authentication test ran.

## Q5 approval reconciliation — 2026-10-07

The owner accepted the source realization and clarified manual host sync before
moving to Q6. FR-003, hosting section 6, ADR-027, package spec/plan/tasks, K16 and
contract/security test intent now record that decision. The acceptance wording
distinguishes reconnect, explicit host transfer and upstream renewal, and adds
interrupted-transfer and shared-code parity assertions. No interface/schema,
product code, dependency or deployed resource changes in this reconciliation.
Closed source/mapping definitions remain required before T001 completion.

## Q6 — approved shared network-control and provider-outer enforcement

The owner accepted S2's six architectural constraints with the source-verified
refinements below on 2026-10-07, then moved the discussion to Q7. Keep the first
Kubernetes hosting release's
explicit strong-mode rejection until its complete enforcement implementation
and qualification exist. Define the extension points now so later strong mode
adds a provider realization to the shared components, not another policy engine,
admission state machine or lifecycle owner. This approves the design constraints;
it does not activate incomplete interfaces or authorize production work.

### What can actually be shared

The existing network-control implementation owns route derivation, active Codex
endpoints, private Hub ingress, TLS/SNI policy, verification, health and typed
quiescence. The gateway/resolver protocol logic in
`crates/spacesuit-core/src/network_control/services.rs` is reusable. Its current
`HostPolicyServices::start` binds native loopback listeners and its bindings
contain synthetic IPv4 addresses/native loopback ports; relocation requires a
small explicit endpoint/listener binding seam, not an unchanged binary claim.

There are additional concrete restrictions that the review's recommendation
must not overlook:

| Current source/contract | Required scoped extension |
|---|---|
| `IFC-NETWORK-CONTROL-ENFORCEMENT-001` INV-9 and `schema.json` `EffectiveNetworkInput.defaultEgress` fix strong input to `deny`; `compile_network_control` rejects default-allow | Share common plan/identity/route/admission machinery through a closed baseline-versus-restricted case. Preserve all restricted-case validation; never manufacture a strong-containment proof for baseline isolation |
| Rust `NetworkProvider` allows only Docker; `NetworkPolicyPlan` and observed receipts use `LocalSingleContainerTopology`; validators reject other placements | Add the hosting-provider/topology variants and provider-observed facts explicitly. Keep the native branch and its tests unchanged |
| Schema `ProviderOuterTopology.controllerPlacement` is fixed to `native-host-process`, and its existing provider discriminator is `kubernetes-targets` | Add an in-cluster trusted Controller placement and a distinct hosting-provider case. External-cluster target access does not become hosting authority |
| `SPEC-NETWORK-CONTROL-001-ENFORCEMENT` step 5 requires native-host policy services for its local realization | Scope that existing requirement to Docker and define the equivalent workload-inaccessible Kubernetes placement; retain exact route/TLS/health checks |
| `HostPolicyServiceBinding`, native listener creation and Docker interception/routing | Keep policy/DNS/SNI protocol behavior shared; make physical listener addresses, workload-visible route endpoints and routing realization provider-owned, with exact binding verification |

These approved amendments must be authored in the owning network-control boundary
before T001 completion. Current closed contracts have not yet been revised. Adding
`Allow`
to a Rust enum does not establish compatibility with the current strong schema.

### Six accepted constraints

1. **One shared planning and admission path.** Network-control owns normalized
   intent, origin/attachment inventory, requested private ingress, DNS policy,
   allowed endpoints, evidence validation, health decisions and quiescence.
   Kubernetes translates authorized effects and returns physical observations.
   A baseline-isolation result proves only its declared control/peer boundaries;
   a restricted result still requires the complete strong verification record.
   Neither provider configuration nor a successful API request creates a grant.

2. **One Kubernetes startup contract.** Keep Q2's trusted closed bootstrap and
   fresh Pod/container/boot binding. Default allow opens once after its required
   checks and healthy admitted work survives Controller disconnection. Strong
   mode uses the same handshake plus the three-second stdin lease over API
   attach; EOF, invalid/stale input or expiry closes execution. Automatic
   kubelet restart starts only the closed bootstrap and needs fresh admission.
   S2's statement that stdin cannot fit is superseded by Q2's research. The
   lease stops execution; independent outer enforcement still protects packets.

3. **Preserve workload authority and make DNS explicit.** Use Q2's separation
   between trusted transient administrative capabilities and workload authority.
   The restricted workload has no enforcement-administration capabilities,
   including NET_ADMIN/NET_RAW/BPF/SYS_ADMIN, hosting API credential, host
   namespace or extra ungoverned attachment. Its initially qualified strong cell
   is the zero-capability workload. Explicit other privilege requests keep
   their current eligibility/support meaning; do not silently strip them or
   describe expanded authority as verified. Pod DNS settings are derived from
   the accepted plan. Strong mode selects only its policy resolver, with
   `dnsPolicy: None` and explicit `dnsConfig`; ambient cluster DNS is no fallback.

4. **Reserve the existing policy services outside the primary.** For later
   strong mode, use one per-environment policy Pod in the existing workload
   namespace for the shared gateway/resolver code, plus its exact internal
   endpoints. Controller owns its lifecycle through the same resource set and
   operation journal. It carries no hosting token, workspace, auth file or new
   persistent store. Only the selected environment reaches its policy ports;
   it is not a general proxy. The primary remains the sole application/state
   writer. A separate trusted policy Pod does not relax that rule, and placing
   it in the workload namespace preserves the system namespace's no-workload
   ingress boundary. Baseline creates no policy Pod. Future limits/resources
   count against admitted quotas and require the strong-mode contract/evidence.

5. **Fix the outer enforcement target and its evidence port.** The kernel/CNI
   enforcement point stays outside all workload processes' authority and covers
   every attachment and IPv4/IPv6 protocol. The provider port must realize and
   inspect the compiled program against exact origins/attachments, return bound
   policy/resource/endpoint identities, observe health and drift, and revoke or
   isolate through the shared failure path. Hostname grants traverse the shared
   resolver/gateway; they never become unrestricted direct resolved-IP grants.
   Preserve explicit IP/CIDR routing, anti-spoofing and end-to-end upstream TLS.
   Node/control-plane/metadata paths, NAT, direct Pod/Service addressing,
   additional allow policies and alternate protocols need actual external proof.
   A later qualified CNI/node enforcement profile must provide default drop
   independently of per-environment policy deletion and control-process health.
   Ordinary NetworkPolicy alone is not that profile. Q6 does not grant Controller
   node-administration authority or select/install a new node daemon.

6. **Check running state, with truthful failure handling.** Use provider watches
   and bounded reinspection for effective policies, selected identities,
   attachments, DNS, policy-service endpoints and enforcement health. Include
   extra additive policies and changed selectors, not only owned-object deletion.
   Detected boundary loss blocks new work and uses the shared quiesce/stop path;
   repair requires fresh current evidence. A baseline API-observation outage
   alone preserves already-running work under Q4, while preventing new admission
   and any claim of fresh verification. Strong mode treats stale/unknown required
   health as failure and expires the lease. Polling followed by shutdown cannot
   prove zero escaped packets: the independent default-drop floor must hold
   during deletion, crashes and partitions. An unproven stop/denial is reported
   as such, never as successful containment.

### Concrete amendment and qualification boundary

ADR-027, hosting section 4, FR-005, package and threat/test artifacts now record
the accepted constraints. The scoped network-control interface/design extensions
listed above still need their exact versioned definitions during T001.
Baseline network facts feed the shared baseline case;
they cannot form a second policy authority. C2/C8 additionally require the exact
baseline rule/probe matrix before T001 completion: authorized Hub SSH, selected
DNS, default-allow egress and declared infrastructure/peer exclusions, observed
address-family/NAT behavior, bounded reachable controls, missing-proof results
and running-drift actions. That matrix remains outstanding; this proposal does
not claim the existing prose is implementation-complete.

The first hosting delivery adds no strong policy Pod or new node component.
Strong activation later requires its exact CNI/node mechanism, installation
authority, listener/routing bindings, bounded footprint and complete existing
negative/failure matrix. This is provider realization work behind the defined
seam. A provider that cannot keep the required outer boundary closed remains
unsupported; source reuse or a topology name cannot replace that proof. Native
Docker strong mode keeps its current mechanism and mandatory regression suite.

Required evidence includes denied continuous traffic during policy removal or
broadening; gateway/resolver/Controller/inspector loss; stale watches; Pod and
container restart; node/metadata/API alternatives; both address families and
all IP protocols; preserved application-level allow paths; current boot/plan
binding; and exact quiescence/recovery with no stale admission replay. Default
allow separately proves the isolation it claims and continued healthy work
during Controller loss. No live Kubernetes networking experiment ran here.

Primary references checked for the proposal:
[Kubernetes NetworkPolicy](https://kubernetes.io/docs/concepts/services-networking/network-policies/)
documents additive allows, local-node exceptions, protocol limitations and
undefined ordering relative to address rewriting. Those limits are why a policy
object/watch cannot supply the strong proof by itself.
[Pod DNS configuration](https://kubernetes.io/docs/concepts/services-networking/dns-pod-service/#pod-s-dns-policy)
defines explicit `None`/`dnsConfig` selection.
[Pod API](https://kubernetes.io/docs/reference/kubernetes-api/core-resources/pod-v1/)
defines the attach/stdin fields used by Q2; runtime qualification remains required.

## Q5 reconciliation / Q6 proposal checks — 2026-10-07

This drafting step changes ten authored files: FR-BACKEND-KUBERNETES-003-INPUTS,
SPEC-BACKEND-KUBERNETES-001-HOSTING, TC-CON-BACKEND-KUBERNETES-001,
TC-SEC-BACKEND-KUBERNETES-001, ADR-027, WP-026 `spec.md`, `plan.md`, `tasks.md`,
`acceptance.md`, and this review-response report. Q5 is approved and reconciled
at the design/test-intent level; Q6 remains a proposal for individual decision.

| Exact command/check | Result |
|---|---|
| `python -I -B bin/spec-tools validate schema --profile agent` | PASS |
| `python -I -B bin/spec-tools validate traces --profile agent` | PASS |
| `python -I -B bin/spec-tools validate interfaces --profile agent`, `GITHUB_BASE_REF=main` | PASS; no interface/schema changed |
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 5 valid, 13 rejected, 15 identity vectors, 32 scenarios; zero live cases |
| `git diff --check` | PASS |
| Relative Markdown-link check over changed files | PASS: 20 links, none missing |
| `git diff --name-only -- crates images Cargo.toml Cargo.lock` | No product/image/dependency changes |

These commands use the existing repository interpreter against `f3477d0` plus
the local amendments. Full trusted validation was not repeated during this
bounded authoring step; the earlier failed run and protected ownership/trust
prerequisite remain unresolved. No SVG changed, and no cluster resource, secret,
source file, packet probe or runtime was created or exercised. Current runtime
acceptance remains NOT_RUN; no completed T001 or security guarantee is claimed.

## Q7 — approved Kubernetes client and contained async runtime

**Owner accepted Q7 on 2026-10-07:** use kube-rs and Tokio
inside the Kubernetes provider and native Kubernetes transport. Keep core,
shared lifecycle/setup/CLI semantics and Hub/session code synchronous and free
of Kubernetes/Tokio types. The selected Controller executable and native CLI
will acquire transitive async dependencies, but only a Kubernetes operation
starts the adapter runtime. Design/test intent is reconciled; Cargo files remain unchanged.

### Source-checked fit and cost

The current workspace uses Rust 1.94/edition 2024, synchronous `ureq 3.4.0` and
`tungstenite 0.30.0`, with `rustls 0.23.43`/ring already in Cargo.lock. It has
no Tokio, Hyper or kube dependency. Existing HTTPS/WebSocket libraries do not
provide Kubernetes object/configuration/watch/remote-command semantics by
themselves. Implementing all of that locally would enlarge the backend harness.

The inspected release is **kube-rs 4.2.0**, published 2026-07-22. Its tagged
manifest declares Rust 1.89, edition 2024 and Apache-2.0; it depends on
**k8s-openapi 0.28.0** (Apache-2.0), whose version features include 1.35 and 1.36.
This is a compatible candidate at the manifest/API level, not a compiled or
qualified Spacesuit lockfile. Final exact resolution and transitive review
must retain Rust 1.94 and pass on the supported native/Linux targets.

| Accepted dependency direction (resolution still pending) | Purpose and boundary |
|---|---|
| `kube = 4.2.0`, defaults off; `client`, `rustls-tls`, `ring`, `ws` | Typed resource API/configuration and upstream exec/attach/port-forward implementation, using the existing TLS/crypto family |
| `k8s-openapi = 0.28.0`, `std` and exactly `v1_35` selected at the application build boundary | Common stable API types for the existing 1.35/1.36 matrix; no generated first-party API corpus, implicit `latest` feature or multiple version features |
| Tokio 1.x, exact lockfile selected at implementation | One continuing async executor; explicit runtime/I/O/time/sync features, without first-party `full` feature selection |
| Standard futures/I/O utilities only as directly used | Bounded streams and cancellation; no custom framework |

The kube client brings Hyper, Tower, Tokio, futures, tokio-util and
tokio-tungstenite; its own features also enable some Tokio macros/signal support.
The tagged release uses tokio-tungstenite 0.29, so the existing synchronous
tungstenite 0.30 is not automatically the same dependency instance. Record any
duplicate versions in the real lockfile; do not upgrade unrelated Docker code
just to hide them. Keep rustls/ring selected explicitly and avoid a second TLS
stack. The workspace's `unsafe_code = forbid` remains for first-party Rust;
it never meant every transitive crate contains no unsafe implementation.

Do not enable kube `runtime`, `derive`, `admission`, optional OAuth/proxy or
unstable features without a concrete accepted use. Raw typed `Api::watch`
provides change signals; the provider invalidates observations and performs
bounded relist/reinspection after gaps/expiry/errors. No informer store or
operator reconciliation loop becomes a second lifecycle authority. This small
observation loop must handle resourceVersion expiry and missed events; the
shared journal/admission logic remains the decision owner.

### Process and stream ownership

Use one process-lifetime runtime in the Kubernetes adapter, shared by all of
that process's clients and streams; native CLI instances retain it until their
last session ends. Start with two I/O workers and at most four blocking-pool workers, bounded
queues and existing operation quotas. Measure this budget against the existing
Controller/native resource limits during implementation. Do not create a
runtime per request/environment or a new process/store. Docker selection and
the Hub do not start a Kubernetes executor.

Keep the synchronous effect facade narrow. Ordinary calls dispatch bounded
work and wait on their result from synchronous threads. Interactive byte
streams use backpressure and an owned cancellation/lifetime guard. No blocking
shared lifecycle/filesystem/crypto work runs on an async I/O worker, and no
nested `block_on` is called from it. A multi-thread runtime continues polling
watches, streams and future strong leases between facade calls; an intermittently
driven current-thread runtime would freeze them outside `block_on`.

Own the upstream `AttachedProcess`/`Portforwarder` and pump tasks for each session,
drain stdout/stderr concurrently, inspect exit/status/error channels and bound
buffering. Closing a stream cancels its pumps and explicitly aborts/joins the
underlying transport within the existing shutdown budget. A forwarded socket
or clean WebSocket close is not a successful command result. Distinguish finite
API/handshake deadlines (the existing 30 seconds) from legitimate long-lived
sessions; do not apply a blanket 30-second read timeout to idle SSH or leases.
Full cancellation does not prove the remote process stopped; Q2 and the shared
operation journal determine the resulting observation/recovery.

### Authority and recovery constraints

- Native configuration comes only from the selected file/context through an
  explicit custom kubeconfig load. Do not use `Config::infer`, default-context
  fallback or debug URL overrides. The Controller uses only its projected
  service-account credential and selected API/CA; native credential plugins
  cannot enter its image or run from project input. Require verified TLS.
  Exercise token/CA projection rotation through the library; this is separate
  from Q3's static Hub-control certificates.
- Set kube `default_retry` false. Shared operation identity, deadlines and
  reconciliation control mutation retry; timeout/cancellation stays uncertain.
  Read/watch reconnect may use bounded backoff, but cannot renew a stale grant.
  Never replay an exec, host-file upload or command after an uncertain reply.
- Library exec/attach/forward APIs address Pod names, not immutable container
  instances. Keep Q2's boot/Pod/container handshake on the same stream before
  releasing a helper operation, and verify existing SSH/session identity before
  forwarding useful work. A preflight GET alone does not eliminate replacement
  races. No transparent stream reconnection substitutes a new Pod/container.
- The upstream remote-command implementation negotiates WebSocket v5/v4, with
  stream-close semantics differing between them. Qualify the actual API/proxy
  path's binary I/O, stdin EOF, status, TTY resize and forwarding behavior. Reject
  an unsupported path explicitly; do not add an unapproved SPDY/kubectl fallback.
- Return bounded typed reasons without raw API objects, auth-plugin output,
  credentials, paths or stream content in evidence. Transport-library success
  never supplies lifecycle, application-readiness or isolation proof.

### Required implementation evidence and accepted amendment

ADR-027, module/hosting design, package spec/plan/tasks and contract/integration
intent now record this approved dependency/runtime choice. Before adding
production dependencies, record the exact direct/transitive versions, feature
graph, licenses and MSRV; run the ordinary build/security/license checks and
measure binary/startup/thread/memory impact without retaining a bulk corpus.
No new service or persistent store is justified by this choice.

Required tests cover concurrent streams/watch/lease progress while synchronous
callers are idle or busy; saturated queues and cancellation; projected credential
rotation and TLS rejection; response-loss/429/5xx/410 handling without duplicate
mutations; container replacement during connect; binary stdin/EOF/status/error
propagation; and stream/process cleanup. Run actual exec/attach/forward paths on
both supported Kubernetes minors and existing Windows/macOS clients, then the
shared Docker/Kubernetes conformance and Docker regression suites. No dependency
resolution, product compilation or cluster experiment was performed for Q7.

Primary sources checked: tagged [kube workspace manifest](https://github.com/kube-rs/kube/blob/4.2.0/Cargo.toml),
[client manifest](https://github.com/kube-rs/kube/blob/4.2.0/kube-client/Cargo.toml),
[generated API manifest](https://github.com/Arnavion/k8s-openapi/blob/v0.28.0/Cargo.toml),
[feature guide](https://kube.rs/features/),
[configuration API](https://docs.rs/kube-client/4.2.0/kube_client/struct.Config.html),
[remote-command code](https://github.com/kube-rs/kube/blob/4.2.0/kube-client/src/api/remote_command.rs),
[port-forward code](https://github.com/kube-rs/kube/blob/4.2.0/kube-client/src/api/portforward.rs),
[protocol negotiation](https://github.com/kube-rs/kube/blob/4.2.0/kube-client/src/client/upgrade.rs)
and [Tokio's synchronous bridge guidance](https://tokio.rs/tokio/topics/bridging).

## Q6 reconciliation / Q7 proposal checks — 2026-10-07

This step changes twelve authored files: FR-BACKEND-KUBERNETES-005-ISOLATION,
SPEC-BACKEND-KUBERNETES-001-HOSTING, TM-BACKEND-KUBERNETES-001,
TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, ADR-027,
WP-026 `spec.md`, `plan.md`, `tasks.md`, `acceptance.md`, `architecture.md`, and this report.
Q6 is accepted and reconciled at the design/test-intent level. Q7 remains the
next individual dependency/runtime decision; Q8 and Q9 remain open.

Initial checks ran against `e42f33f` plus these local amendments. Concurrent
diagram commit `e73374e` was then preserved in full; the guide's Q6 status was
reconciled without changing either new SVG. The focused checks below were
repeated over the combined draft using the existing repository Python environment.
The initial PATH interpreter lacked the specification tooling
dependencies; rerunning with that existing environment produced these results
without installing anything:

| Exact command/check | Result |
|---|---|
| `python -I -B bin/spec-tools validate schema --profile agent` | PASS |
| `python -I -B bin/spec-tools validate traces --profile agent` | PASS |
| `python -I -B bin/spec-tools validate interfaces --profile agent`, `GITHUB_BASE_REF=main` | PASS; no closed interface/schema changed |
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 5 valid, 13 rejected, 15 identity vectors, 32 scenarios; zero live cases |
| `git diff --check` | PASS |
| Relative Markdown-link check over the twelve changed files | PASS: 49 links, none missing |
| `git diff --name-only -- crates images Cargo.toml Cargo.lock` | No product/image/dependency changes |

Full trusted validation was not repeated during this bounded authoring step.
The earlier failed run and protected ownership/trust prerequisite remain
unresolved. No SVG, production dependency, process, store or cluster resource
was added. Q6's exact network contracts and baseline matrix still need authoring;
Q7 has source/API research, without dependency resolution or runtime proof.
T001 completion, implementation authorization and G12 remain unclaimed.

## Q8 — proposed reference environments and verification tiers

**Withdrawn by the owner.** This section preserves the earlier proposal for
review history only. Its VM environment and manual tier are not current
requirements; the automatic local contract linked in the decision table governs.

**Recommendation for the individual Q8 decision:** adopt an automated tier and
a human tier, with explicit subcase coverage. Use k3d for local component checks
and a real multi-worker reference environment for full hosting acceptance.
Both tiers contribute to the same K01–K32 verdicts; every required subcase must
pass. The runner and infrastructure are separate dimensions: a cluster fault
can be automated, while a client journey can require a human on that cluster.
This proposal changes no runner, catalog, production code or deployed resource.

### Concrete reference environments

| Environment | Proposed configuration | Evidence it can supply |
|---|---|---|
| Local component environment | k3d 5.9.0, pinned K3s image, one server and two agents; Cilium with kube-proxy retained; approved seccomp profile installed in the node filesystem. Install upstream CSI host-path only for isolated synthetic storage/API tests on its selected node. | API/exec/forward, resource construction, policy packet checks, bootstrap and negative admission/component tests. Host-path/local-path cannot qualify durable cross-node hosting or pass production storage admission. No admission bypass or credential-bearing full workload test is added for this environment. |
| Full reference environment | K3s on three independently controllable Linux VMs: one server and two workers, with separately backed node disks; Cilium; Longhorn V1 engine with three storage replicas across those nodes, RWOP system/environment claims and an RWX selected-input claim. Install Q2's exact seccomp profile and required node packages. | Automated real-work/lifecycle/storage/security/client tests, cross-worker drain/reattachment, backup/restore, and both fenced and unfenced K21 branches. An out-of-band VM power operation must positively fence the selected worker; deleting a node container or applying a taint alone is insufficient. |

Cilium 1.20.2 and Longhorn 1.13.0 are source-checked candidates, not a qualified
combination. Cilium lists Kubernetes 1.35/1.36 compatibility; Longhorn documents
RWOP/RWX and K3s installation, with NFSv4 client and V1 iSCSI prerequisites.
Disable K3s flannel and its separate network-policy controller when selecting
Cilium, retain kube-proxy, and freeze exact images/charts/configuration. Use
RWX with read-only mounts for shared RO input tests; Longhorn does not advertise
ROX. This CNI choice makes no Q6 strong-mode claim.

The upstream host-path CSI driver is a single-node, non-production sample;
installing it does not make k3d a supported hosting cell. WP-012 proves k3d
creation and selected kubeconfig CRUD, not hosting/storage/network qualification.
Do not promote those results or loosen the accepted storage preflight.

Before a full run, freeze exact K3s/Kubernetes patches for 1.35/1.36, kernel,
containerd, CNI/CSI/chart/sidecar digests, seccomp digest, release/client versions,
StorageClasses, placement, node resources and out-of-band fencing commands.
Keep the existing amd64/minor and arm64/primary-minor obligations. The first
controlled qualification of an explicit candidate is not an advertised support
claim; all prerequisite proofs and normal admission checks still apply.

Footprint: reuse one existing local container engine for k3d; full qualification
needs three VMs plus upstream CNI/CSI agents/controllers and their node storage.
Those infrastructure components have privileged node access and CRDs; they are
owner-managed cluster prerequisites, not new Spacesuit services or authority.
An already available conforming lab cluster may supply the full environment.
Do not install a separate registry, observability stack, distributed test service
or evidence store. Keep two projects, at most three environments and small
synthetic files. Record the resource/disk budget and ownership before provisioning;
this discussion does not allocate VMs or authorize modifying a shared cluster.

### Automation and real-client coverage

Extend the existing `acceptance.py` and finite catalog; keep Rust contract/fault
tests beside the owning code. Add explicit automated subcases and human procedure
references, required environment and NOT_RUN/PASS/FAIL/BLOCKED results. Existing
`realClientRequired` is not an automation classification: K06 already requires
real Slack despite setting it false. A partial command check never passes its
whole case. Proposed coverage, including the review's missing subcases:

| Cases | Automated assertions | Required human contribution |
|---|---|---|
| K01–K04 | Installation/RBAC/resources, invalid prerequisites, repeat installation, independent Hub start/stop with Controller running, registration with zero compute; authenticated remote-clone fixture at first launch | Private prerequisite/credential setup and reviewed installation selection |
| K05 | Real headless edit, independently executed fixture tests, healthy reuse, exact Pod/PVC/generation comparisons, separate managed app-server readiness/process proof | Official CLI attachment and real managed-thread behavior |
| K06 | Shared Fresh/replay/conflict/concurrency tests and resource counts | Real Slack Fresh with every native client offline, working Codex authentication and an independently verified edit/test result; occupied/conflicting request |
| K07 | Retained stop/start, stopped Controller restart, file/Git/identity/host-key persistence; exact headless-thread resume as a separate subcase | Managed app-server same-thread/enrollment continuation |
| K08–K10 | Fixture diff/test and exact identity comparisons around each action | Disconnect A; real Slack progress/steer/interrupt; B's Desktop, phone Remote and VS Code SSH edit/test journeys |
| K11–K13 | Pod/service/process faults, generations, journal recovery and lost replies; an increment-once canary detects turn replay | Actual managed-thread recovery and uncertainty handling through existing clients; reconnect without reissuing an uncertain prompt |
| K14–K18 | API/credential/peer denial, allowed network controls and continuous policy drift; copy/live/auth modes, shared RW file/manual host refresh; unsupported requests; partial failures including private image/clone credentials | Owner seeds live credentials privately; real upstream authentication renewal must be exercised, not simulated |
| K19–K20 | API/provider outage boundaries, quotas/resources and full disk, with explicit expected reason codes and no false absence | Provider interaction where needed to prove real delivery recovery |
| K21 | Controlled graceful drain/eviction and unfenced-partition refusal; no successor writer; post-fence durable reattachment and identity assertions | Out-of-band fencing and verification of the selected worker's power/storage state; exact approved operator commands |
| K22 | TLS peer/expiry/renewal/revocation, projected credential rotation and disclosure rejection | Private issuance/trust-change action and independent old-key rejection witness |
| K23–K24 | Offline-native Codex update/idle activation, busy deferral, quiesced deployment upgrade/rollback and identity/durability checks | Existing managed-client continuation after update/rollback |
| K25–K27 | Timings/resources, coordinated backup/restore into retained claims, retained uninstall/reinstall and exact cleanup | Reviewed backup/restore selection and same managed-thread continuation |
| K28–K29 | External-target credential separation plus shared collaboration authorization/state assertions | Actual external-cluster task and real Slack collaboration/client actions |
| K30–K32 | Exact owned cleanup beside foreign canaries, common Docker/Kubernetes conformance, workspace checks, signed artifacts and matrix aggregation | Structural single-implementation review, affected installed Docker client journeys and owner G12 verdict |

T1 is valid, but its suggested shortcut is insufficient: current
`spacesuit codex` calls `spawn_headless_codex` with an invocation beginning
`codex exec`; it does not use the managed app-server. It can automate a real
file change and explicit CLI-thread resume, after qualifying the pinned upstream
resume/event format. It cannot alone establish the same managed app-server,
process generation or cross-client thread. Keep those assertions separate.
Reuse the existing Radio/session driver for bounded integration tests where it
already supplies the real path; do not create a second product agent driver.

For the headless fixture, start with the existing failing `total.py` and three
unit cases. Require a changed implementation file and external
`python3 -m unittest -q` exit 0, then require another persisted change after
explicit same-thread resume. A model's statement that tests passed is not proof.
Use one fsynced increment canary for uncertain-turn tests; its value must never
increase through automatic replay. These are objective checks for T6's useful
work requirement; exact bounded error codes/deadlines come from owning contracts.

### Observables and remaining T1–T6 work

T2 is valid for the unbound assertions, but some source fields already exist:

| Observable | Source and precise boundary |
|---|---|
| Environment/app-server generation | Current `spacesuit list --project ID --format json`, schema `spacesuit.list/v2`: select the exact project/environment, then `projects[].environments[].environment.environmentGeneration` and `.appServerProcessGeneration`. Preserve these fields through Q1 extraction and add WP-026 runtime selection through the pending command contract. Do not substitute Pod restart count. |
| Pod, container and retained claims | Exact-name `kubectl --context ... -n ... get ... -o json`; compare `metadata.uid`, the selected `status.containerStatuses[].containerID`, and both PVC `metadata.uid` values against the admitted provider observation. Pin the namespace UIDs too; label selection alone is insufficient. |
| Upstream thread | Existing managed driver validates `thread/read`/`thread/resume` response identity against its selected thread reference. Bind the test to that real session/route plus the official client identifier. For headless JSONL, the existing wrapper's `runId` is an invocation ID, not a thread ID; pin and validate the upstream event's field before adding automated resume assertions. |
| Exactly one ready app-server | Requires a trusted compute-bound process observation plus the real session handshake. Neither one Ready Pod nor a generation integer proves a process count. Publish the exact existing diagnostic/helper command and closed output field in C1/T001 before the test may run; this observable remains unbound today. |
| Real effects and no replay | Independent fixture diff, deterministic test exit code, fsynced canary digest/value and exact receipt outcome/error code; no raw transcript or model self-report. |

T3's PowerShell/selector corrections remain in the prior record. Extending the
runner also requires fixing its current post-capture 4-MiB check: bounded output
must be enforced while reading, not after `subprocess.run(capture_output=True)`
has already buffered it. Keep deadlines/cancellation and private failure
inspection; do not retain raw stdout/stderr as evidence.

T4's seven missing assertions are assigned above: offline Slack Fresh/auth (K06),
credentialed clone (K04/K05), both-provider sharing (K31), independent Hub control
(K03), shared RW/manual refresh (K16), drain/eviction (K21) and running policy
drift (K15). Their commands and output bindings still need authoring/execution;
listing them does not close the findings. T5 requires the exact current Docker
journey commands and new shared conformance runner to be frozen in K31, alongside
`cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets --all-features -- -D warnings` and
`cargo test --workspace --all-targets --all-features`. Do not invent an executable
test name or mark it automated before the implementation exists. T6 requires
each quantitative pass rule, expected typed error and deadline to be attached
to its subcase before T001 closes.

If Q8 is accepted, amend the existing acceptance runbook/catalog/checker,
quickstart, hosting qualification section, plan/tasks and owning test intent.
Keep catalog assertions/runner availability honest throughout drafting. No new
module, runtime interface, service, agent driver or evidence corpus is proposed.
The selected cluster receipt/diagnostic output bindings are part of the already
pending C1 contract completion; Q8 does not silently activate them. Full trusted
validation, all required live cells and owner G12 acceptance remain mandatory.

Primary sources: [k3d 5.9.0](https://github.com/k3d-io/k3d/releases/tag/v5.9.0),
[Cilium on K3s](https://docs.cilium.io/en/stable/installation/k3s/),
[Cilium compatibility](https://docs.cilium.io/en/stable/network/kubernetes/compatibility/),
[sample CSI scope](https://github.com/kubernetes-csi/csi-driver-host-path),
[Longhorn access modes](https://longhorn.io/docs/1.13.0/nodes-and-volumes/volumes/create-volumes/),
[Longhorn prerequisites](https://longhorn.io/docs/1.13.0/deploy/install/) and
[Kubernetes RWOP semantics](https://kubernetes.io/docs/concepts/storage/persistent-volumes/#access-modes).
These establish candidate fit/limitations, not Spacesuit runtime qualification.

## Q7 reconciliation / Q8 proposal checks — 2026-10-07

Nine authored files changed: ADR-027, ARC-MOD-BACKEND-KUBERNETES-0001,
SPEC-BACKEND-KUBERNETES-001-HOSTING, TC-CON-BACKEND-KUBERNETES-001,
TC-INT-BACKEND-KUBERNETES-001, WP-026 `spec.md`, `plan.md`, `tasks.md`, and this
report. Q7 is accepted and reconciled at the design/test-intent level; Q8 is
the next individual decision and Q9 remains pending.

These checks first ran at `a3f44155ff0cfe135d8bea01c93e8e36f6595cc2` plus these
amendments, using the existing repository Python environment. Concurrent diagram
commit `c3741f4` was then preserved, and the focused checks repeated on the
combined draft. The diagram work in `e73374e`, `a3f4415` and `c3741f4` is preserved
in full; this amendment changes none of the four SVGs.

| Exact command/check | Result |
|---|---|
| `python -I -B bin/spec-tools validate schema --profile agent` | PASS |
| `python -I -B bin/spec-tools validate traces --profile agent` | PASS |
| `python -I -B bin/spec-tools validate interfaces --profile agent`, `GITHUB_BASE_REF=main` | PASS; no closed interface/schema changed |
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 5 valid, 13 rejected, 15 identity vectors, 32 scenarios; zero live cases |
| `git diff --check` | PASS |
| Relative Markdown links across the nine changed files | PASS: 21 links, none missing |
| Q8 coverage-table IDs against K01–K32 | PASS: all 32 mapped; this does not execute any subcase |
| Product/image/Cargo/four-SVG diff | Empty |

Full trusted validation was not repeated during this bounded authoring step;
the earlier failed run and protected ownership/trust prerequisite remain
unresolved. No cluster, VM, image pull, dependency resolution, production code,
test-runner implementation or live client action was performed. Q8's proposed
environment is source-checked only. Exact pending contracts, T001 completion,
implementation entry and G12 remain unaccepted.

## Autonomous strong-mode completion — 2026-10-07

The owner rejected separate k3d/VM environments and human acceptance tiers,
required automatic tests on local k3d, and asked for strong mode to be fully
specified without further individual design questions. The current Q8/Q9/Q10
rows implement that direction. Historical statements above that defer strong
mode or await Q8/Q9 discussion no longer govern this amendment.

The new strong design closes the inherited channel/authority/placement choices:
private Kubernetes API-exec streams, the fixed node-guard authority on dedicated
nodes in its own namespace, and non-root policy Pods outside that pool. It
defines closed typed messages, route/listener translation, complete physical
identity binding, both packet paths, init/restart behavior, continuous external
inspection, three-second leases, exact removal and resource bounds. Node and
Pod rules share semantics but have placement-specific compiled digests.
Application-container restart cannot assume init ran again.

Network v5, provider v3 and runtime v7 reconcile the corresponding contracts;
qualified Kubernetes strong work is runtime-managed and can Fresh/start/restart
while native clients are offline. Docker's native strong path and deferred
WP-023 scope are retained. The 38-case catalog adds K33–K38 and extends K06,
K19 and K21. All actions are automatic, including real clients. The synthetic
schema checker and five partial command subchecks are not live acceptance.

The validation and remaining entry conditions are recorded in the latest
[specification report](specification.md). The separate non-network C1/effect
mapping and trusted ownership updates still precede implementation.
