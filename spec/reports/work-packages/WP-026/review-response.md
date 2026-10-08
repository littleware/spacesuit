# WP-026 review analysis and amendment decisions

Date: 2026-10-07. Review baseline: `49973e00481731eed0edb571d9430a96e7c51bb6`.
This records the ongoing analysis and amendment decisions for the
[external PR review](https://github.com/littleware/spacesuit/pull/176#issuecomment-6048872059)
and revisits [R1–R6](review.md). Findings are assessed against source and the
canonical contracts. A proposed resolution is not a completed correction or
runtime proof. Individual decisions and review dispositions are still in
progress. Production implementation and G12 remain unapproved.

## Decisions and remaining proposals

Q1 was approved by the owner on 2026-10-07 in this review conversation. Q2 now
has a concrete researched draft, and the owner directed publication of the
updates and progression to Q3. Q3–Q9 remain for individual discussion; there
is no batch approval or production authorization.

The comment's D1–D7 preserve the intended outcome: independently running cluster
work, shared key components, small backend harnesses, optional Hub, live cluster
inputs, and a credible path to the full strong sandbox. D5 permits deferral of
strong mode only with the necessary seams fixed now. These directions do not
by themselves prove a bootstrap, CNI, CSI or concurrent authentication mechanism.

The following records Q1, the Q2 draft and the recommended answers to Q3–Q9. Approval of Q1
authorizes its draft boundary, requirement and test-intent corrections. It does
not activate interfaces, decide primary startup or authorize implementation.

| Decision | Recommended draft direction | Consequence and boundary |
|---|---|---|
| Q1 — shared code | Put the Controller executable/service, private admin types, registration, prepared launch/Fresh completion, setup sequence and Codex update orchestration in one shared runtime implementation. Keep the existing core `RuntimeBackend` port and generic Controller. Docker and Kubernetes implement physical effects. The CLI command layer uses the shared admin API. | One shared runtime crate plus the already proposed Kubernetes adapter; no second Controller, journal or setup implementation. Move/rename the concrete Docker service/admin/preparation types; keep genuinely Docker-specific realization, image build and engine effects in that adapter. |
| Q2 — primary startup | Defined for review in the [Q2 proposal](../../../work-packages/026-kubernetes-hosting/q2-primary-start.md): shared setup/admission, unchanged native Docker strong mechanics, a transient Kubernetes execution helper, the existing supervisor/tini, and one shared seccomp source resolved to OCI node profiles. | The trusted API-exec context has six fixed administrative capabilities; bootstrap and ordinary workload processes drop them. Protected static helper packaging, separate bootstrap UID, exact per-mode authority, fresh-start binding, detached spawn and file effects are specified. Linux mechanism checks passed; Kubernetes implementation/qualification is not claimed. No further feasibility package is needed to choose Q2's mechanism. Owner ratification and the remaining interface decisions still precede production implementation. |
| Q3 — control TLS | Proposed below: one dedicated installation CA, fixed peer SANs, TLS 1.3 and separate owner-provisioned Secrets. Rotation replaces the CA and both leaf keypairs, removes old trust, and deliberately restarts Hub/Controller. Use finite operator-selected validity. | Authentication comes from TLS and fixed peer checks. Existing JSON framing is bounded but unauthenticated. Retain Hub authorization and closed Controller operations; remove the invented caller-enrolment store, hot reload, 60-second revocation and arbitrary 90-day limit. Restart closes existing connections; replacing the CA is what rejects still-valid old certificates. Control downtime is explicit. |
| Q4 — namespace identity | Keep UID pinning and fix R4 with exact-name GET of both namespaces at Controller startup/admission. | Object UID checks protect existing objects; they do not bind a fresh create to the original namespace. The grant reveals only those namespace objects, adds no Secret/Pod authority, and can be provisioned by a delegated administrator. No marker object/store is needed. |
| Q5 — live source declaration | Add one private owner-authored binding document to registration, keyed to existing validated input identities, carrying the already defined exact claim UID/path/type/access. Allow several bindings to select the same RWX claim. Add explicit bounded host-to-cluster refresh of selected paths. | Preserve public project configuration and arbitrary supported source kinds. An installation-wide replacement for the whole host home would be an additional mapping/trust convention. A temporary trusted workload-namespace helper can seed/check/refresh the claim; it has no API token, no persistent store and is deleted by UID. At most one helper per serialized operation. Shared file visibility does not guarantee safe concurrent OAuth refresh. See the separate auth decision below. |
| Q6 — strong-mode path | Use existing network-control plan/admission types for baseline isolation. Pin `provider-outer` as the later strong topology, an in-cluster Controller placement, closed-on-start compute, plan-owned DNS, workload capability restrictions and continuous policy-drift observation. Permit future per-environment policy-service resources without changing logical environment ownership. | Baseline still rejects default-deny. One primary/application writer does not mean one Pod of any kind forever. A later gateway/resolver uses the existing core policy implementation outside the workload. Plain NetworkPolicy acceptance never proves the full strong contract; local-node, NAT, additive policy and API-bypass cases need explicit qualification. No gateway Pod or node daemon is added by this draft correction. |
| Q7 — client dependency | Use the established kube-rs client, generated Kubernetes types and its exec/attach/forward support; isolate a Tokio runtime within the Kubernetes adapter/transport. Preserve synchronous shared lifecycle APIs. | Explicitly acknowledge Tokio/Hyper and streaming dependencies instead of implying the existing synchronous client can do everything. No kube-runtime operator framework, resident kubectl or handwritten Kubernetes streaming SDK. Pin compatible versions/features and record transitive/MSRV/license impact before implementation. |
| Q8 — verification tiers | Reuse the project's k3d experience for a reproducible local development cell, with explicitly installed enforcing CNI, RWOP-capable CSI and node seccomp profile. Separate automated contract/cluster/headless tests from human Desktop/Slack/phone/operator journeys. | Stock k3d/local-path storage is not evidence of RWOP or cross-node recovery. The multi-worker fencing cell remains separate. Map every observable to a closed command/output field and every catalog subcase to its runner or exact human procedure. No fake provider or handshake substitutes for real work. |
| Q9 — default project settings | Keep the explicit Kubernetes rejections and document the owner changes: `container.engine.host: deny`, `storage.workspace: volume`, `storage.codex_home: volume`, published image and cluster-resident/copy inputs. | `raw` is an explicit engine-authority request and cannot silently become `deny`; mapping container-local storage to a retained PVC would change ADR-024 semantics. Public configuration remains backend-neutral, while supported values differ. Agents cannot build/run containers in this baseline. |

### Authentication and host refresh decision

Ordinary shared RO/RW files remain in scope, including serialized writes from
two environments and explicit in-place host refresh of selected bytes. A shared
claim needs a qualified RWX driver when consumers run on different nodes.

The inspected upstream file writer at Codex commit
`f73a478c87a78a553f8009e6b26b44cc700c7f35` truncates and writes the existing file
in place. Its auth manager has an in-process refresh semaphore and handles
reused/revoked refresh-token failures. This supports the file-binding correction;
it does not establish a distributed refresh lock or safe independent host/Pod
writers. Qualification must pin the actual distributed Codex version.

Recommended initial authority: the cluster has an independently obtained login;
host refresh is explicit one-way reseeding, with affected authentication writers
quiesced and source capture checked before publication. No automatic bidirectional
credential synchronization or new token broker. Concurrent multi-app-server use
of one refreshing login requires upstream-supported coordination and a real
qualification case; it remains unproven until that exists. If continuous host
mirroring is required, specify its conflict/credential ownership protocol before
adding it to the acceptance promise.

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
services are a future capability and require separate evidence/activation.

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

### Q3 — proposed static Hub-to-Controller TLS

The owner requested individual discussion of Q3 after the Q2 design. This is a
concrete recommendation for that discussion, not owner ratification of Q3 or
an activated shared-interface revision. Hosting section 3, K22 and the diagrams
still contain the earlier unapproved rotation/enrolment proposal; reconcile
them after this decision instead of treating their claims as implemented facts.

**Recommended boundary:** retain the two existing Pods and their separate state.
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
finite and selected by the operator; no product-imposed 90-day cap is proposed.

Rotation is an explicit maintenance operation:

1. Prepare a new dedicated CA and both successor leaf keypairs using the same
   fixed identities. Verify the material privately before cutover.
2. Quiesce control requests, stop Hub and Controller through owner authority,
   and prove the old processes/connections have ended. If their termination is
   uncertain, rotation is incomplete and the normal fencing rules apply.
3. Replace both Secrets with the new trust/key generation, removing the old
   CA, and restart the existing services from their retained state. Verify the
   loaded public fingerprints and a real authenticated control request.
4. Prove that both old peer credentials, a trusted-chain wrong-name certificate,
   an expired certificate and a client without a certificate are rejected before
   any operation is dispatched. Do not restore a compromised CA as fallback.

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

After owner selection, the direct edits are hosting section 3, K22 and the
security/contract test intent, the threat model, the runtime transport appendix
and the affected diagram text. They must prove the real private link, denied
wrong peers/admin operations, exact cutover/old-key rejection, expiry, bounded
handshake failure, retained-state recovery and Docker transport regression.
No live TLS test or runtime implementation is claimed by this proposal.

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
open. No gate, runtime qualification or completion of all review findings is
claimed. Q3 and the remaining shared-contract decisions remain review work.
