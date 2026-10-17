---
id: TC-CON-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Typed effects preserve exact ownership and existing lifecycle
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-16'
level: contract
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS, FR-CODEX-004-HEADLESS, IFC-BACKEND-KUBERNETES-PROVIDER-001]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Typed effects preserve exact ownership and existing lifecycle

## Preconditions

Use the frozen bounded fixture and client execution modes in the
[qualification rules](../../../../work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules).
No user work or real credentials belong in fixtures or reports.

## Steps and expected results

Validate closed documents for both privilege modes against the schema and provider
invariants INV-1 through INV-13.
Verify that two different installation names contend for the same system
namespace and only one original identity can be created. A later or concurrent
second installation is refused without changing the first installation. Repeated
setup with the original identity preserves its Namespace UIDs.
Use the single shared provider envelope and inventory format on both backends;
check common definition fingerprints and current Radio-bearing requests. Exercise
every RuntimeBackend mapping, one-environment engine operation and automatic
source binding through typed inputs, never arbitrary API/JSON effects.

Run parameterized lifecycle/configuration conformance through both concrete
providers. Inject identity races, operation reply loss, create/delete failures,
UID-preconditioned cleanup, unsafe paths, quota races and current-form partial
creation. Exact authenticated absence differs from Forbidden/timeout. One shared
service owns registration, preparation, setup, updates and replay decisions.

Exercise selected Kubernetes exec-open and registered-launch polling failures.
Retain existing classification and no-retry tests, and extend the existing CLI
fallback-response test for its neutral categorical diagnostic text.
Use source review to check added stderr against the allowlist: static action labels,
fixed error codes, retryability, finite categories, numeric status/time and the
existing launch-key digest where already available. Exclude raw messages, bodies,
commands, credentials, paths and environment identifiers; add no capture framework.
Preserve error codes, classifications, uncertainty, deadlines and request counts.
Retain the plan's validation, rebuild and single diagnosed Strong-rerun gates.

Extend existing capture checks for all four observed completion flags on success
and partial flags with a pending status channel on failure; preserve the returned
error code and uncertainty. The failure record uses only the plan's timing,
observed-channel and hashed-identity allowlist after the existing abort. Status
completion without an exit code and uncollected ready siblings must not be
represented as confirmed exit or blocked streams. Keep cancellation, output
bounds, collection ordering and pipe cleanup unchanged; add no drain or retry.
Use source review for the fixed field allowlist and failure-only hashing/emission,
then the existing focused checks and both gated full journeys in the plan.

Export a running environment's workspace through its existing Pod transport and
verify the local archive digest and selected claim ownership. Refuse stopped
environments without starting a Pod, preserve existing destination files, and
leave interrupted streams without a successful archive receipt.

Storage observations preserve the exact PVC UID and its API-reported bound
volume name. Validate the name's current schema, reject a changed claim UID,
and retain unknown/unbound storage as unavailable for readiness. Exercise this
through Controller permissions without cluster-scoped PersistentVolume reads;
the volume name never substitutes for claim ownership or writer fencing.

Test request/frame/queue bounds, expiry/relist, cancellation, projected credential
refresh and continuing transport progress. Admission installs/read-backs/compares
the common compiler's program without launch probes. Both backends preserve same-boot
remote control during observation loss and reject new authority. Binding includes
current namespace and boot identity, with policy
baseline protection and current process/session proof. Automatic TLS rotation must
preserve bounded frames, identity checks and uncertainty recovery.

Verify the bounded process-identity prefix is consumed without changing binary
stdin/stdout/stderr. The original Pod/container/admission binding and captured
PID/start time must address only that process lifetime. Exercise a stale start
time and admitted boot, and confirm refusal leaves the live process untouched.
With a real finite child and unrelated sibling, explicit stop ends only the
selected child within the declared bound. Numeric exit values stay numeric.

Missing process status or failed stop must produce failure without an invented
exit, signal or terminal event. Repeated interrupts coalesce; blocked application
I/O cannot prevent the stop action or bounded local worker release. Ordinary
stream loss, deadline and backpressure send no explicit stop. Preserve the existing
coverage for unknown completion and admitted work without adding interrupted-run
continuation or protocol-frame tests.

Observe the supervisor's managed app-server child through its recorded PID,
start time and executable. A replaced, unreadable or unexpectedly missing child
is unavailable; a confirmed child exit is absent. Unrelated processes, including
processes with inaccessible executable metadata, do not affect that observation.
The existing real session handshake and Codex thread/background-command checks
still establish useful readiness and idle activity.

Exercise strong managed requirements through the existing immutable bootstrap
ConfigMap and exact-file mount. Verify absent/configured/changed/removed intent,
root UID and non-writable mode, content digest and read-only mount identity before
Codex starts. Image-path collisions and links must fail before being hidden.
Replace only the prior owned bootstrap after its Pod stops; interrupted deletion,
template publication or creation must resume without adopting a foreign UID or
changing the running file. Unchanged restart adds no seed step or root execution.

Exercise Controller-to-Hub calls through the existing Hub handlers, covering
native-initiated launch, Hub-initiated launch and background route reconciliation.
Derive the action allowlist from `HubControlHeader`; reject an unknown action,
owner-only administration, extra fields, malformed bodies and header/body/response
lengths above their bounds. At the bound, preserve the exact frame bytes. A lost
reply performs no transport retry. A stopped Hub leaves existing deferred cleanup
visible and never causes Hub-state mounting or system-Pod exec.

Engine apply requests carry the exact observed Hub ingress and applicable policy
listener/peer bindings. Reject missing addresses, mismatched routes/protocols/ports,
crossed environment/namespace/role identities and surplus fields before effects.
Read-back observations retain the same physical bindings. A policy Pod's baseline
can be established while its own services remain closed; its restricted environment
additionally requires the verified listener readiness.

The installed default-mode native journey requests raw host-engine access and a
private engine. Preparation, registration and launch must accept these ineffective
requests. Public human status reports that container-engine access is unavailable
on Kubernetes; JSON status retains its one closed compatibility report and emits
the same fixed limitation on stderr. The note derives from the observed Kubernetes
backend, not from requested grants. Docker and absent backend observations do not
emit the Kubernetes limitation. Existing compiler tests independently verify the
requested-to-effective authority mapping.

Required cases: [K01](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k01), [K02](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k02), [K03](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k03), [K04](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k04), [K05](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k05), [K06](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k06), [K13](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k13), [K15](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k15), [K17](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k17), [K18](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k18), [K20](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k20), [K31](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k31), [K33](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k33), [K35](../../../../work-packages/026-kubernetes-hosting/acceptance.md#k35).

## Evidence and verdict

Retain exact commands, concise assertions, versions, identity comparisons and
timings. Keep secrets, private paths, raw transcripts and bulk output private.
PASS requires every required assertion; missing behavior, required automation or
owner-manual evidence is BLOCKED and contradiction is FAIL. Schema validity alone
proves no runtime claim.
Implementation adds the actual automation links when those tests exist.
