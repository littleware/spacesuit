---
id: TC-CON-BACKEND-KUBERNETES-001
aliases: []
type: testcase
title: Typed effects preserve exact ownership and existing lifecycle
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
level: contract
verifies: [FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-005-ISOLATION]
spec_refs: [SPEC-BACKEND-KUBERNETES-001-HOSTING, SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK]
use_case_refs: [UC-KUBERNETES-HOSTING-001]
automated_by: []
---

# Typed effects preserve exact ownership and existing lifecycle

## Preconditions

Use the exact pinned candidate, approved fixture runtime/namespaces and matrix
defined in [the acceptance runbook](../../../../work-packages/026-kubernetes-hosting/acceptance.md).
The runtime is disposable, explicitly selected, and contains no user work.
Obtain operator/owner credentials privately; never store them in fixtures.

## Steps and expected results

Validate schema examples and authority/traversal rejection now using the WP-026
checker. During implementation, add Rust tests beside provider dispatch and
existing Controller tests for all IFC invariants INV-1 through INV-12.
The checker compares the ten shared Docker/host-control envelope definitions,
rehashes both fingerprints and validates Radio-bearing requests through Docker
and Kubernetes readers. Current Radio behavior remains required on both backends;
K31 additionally proves the real journeys after shared-runtime extraction.
Inject operation IDs, time and API failure before/after create/delete responses.
Assert same request/result selection, no duplicate resources, conflict before
effects, successful exact 404 vs uncertain 403/timeout, UID-preconditioned delete,
safe current-form partial creation cleanup, and schema/plan union compatibility.
Inspect a real cluster for K01-K04 and K18; mocks cannot prove API admission.

Verify all three Namespace UIDs at Controller startup and background admission
with native clients offline. Inject same-name namespace replacement, denied
reads and API uncertainty, including replacement between a successful identity
read and a mutation. No automatic adoption, credential release or project
execution may follow a mismatch; reconcile uncertain effects by exact identity.
An identity-read outage alone preserves already-admitted work under its installed
kernel program in both modes and prevents new admission.

Run one parameterized lifecycle conformance suite through the generic Controller
and shared service with Docker and Kubernetes. Cover registration without
creation, prepared launch, Fresh claim/conflict/completion, lost replies,
partial-creation removal, retained stop/start, recreation, exact removal and
Codex preparation/idle activation/failure recovery. Assert the same logical
outcomes, journal selection and retention rules; allow only the declared
backend resource/transport differences. Inject failure at common operation
boundaries and supplement real effects with deterministic contract fault cases.
Unit fakes alone do not establish conformance of either concrete backend.

Run the same configuration cases through the shared projection path on
both providers: disabled/live/copy authentication, ordinary live RO/RW inputs,
source selection, target/access validation, unavailable/unsafe source and copy
retain-prior/none outcomes. A private cluster mapping cannot enable a declaration
or override its mode, target or access. Reconnection does not capture/upload a
host source. K16 supplies real shared-file/manual-refresh and helper-failure proof.
Source review must find one mode-selection and authentication-maintenance
implementation; provider-specific source resolution and file/mount effects are
the allowed differences.

Exercise shared baseline and restricted plan/admission cases without
allowing baseline observations to form a strong receipt. Verify hosting topology,
in-cluster placement and physical listener/route facts through the versioned
network-control seam, retaining the current Docker validators and regression
cases. Inject policy/selector/endpoint drift, stale watches and reinspection
failure; only the shared health decision authorizes admission or quiescence.
Observation loss preserves installed protection and admitted work in both
Kubernetes modes while blocking new admission. Observed drift installs drop-all
and stops/fences the workload. Compare shared compiler/inspector semantics with
backend-specific namespace and listener bindings; different addresses produce
different program bytes/digests. Docker retains its separate lease behavior.

Inspect the resolved features/licenses/MSRV and neutral facade boundary.
Deterministic transport tests cover response loss, 429/5xx, expired watches (410),
bounded relist, queue saturation, cancellation and container replacement during
connect. Shared operation recovery must prevent duplicate mutations or replayed
exec/uploads. Progress tests keep watches, streams and inspection timers running while
synchronous callers are idle/busy. Verify explicit selected configuration, TLS
rejection and projected credential refresh without ambient fallback. No executor
is started for Docker selection or Hub; inspect thread/stream cleanup and ensure
finite handshake deadlines do not terminate legitimate idle sessions.

Validate `OwnerExecutionContext`, separate configuration plan versions, exact
cluster-source bindings and every existing RuntimeBackend operation mapping.
Ensure the provider pairs the shared versioned envelope with typed physical
extensions; it cannot invent a second lifecycle vocabulary. Test optional Radio
deployment fields in both directions and every kind/API-group/ownership pair.
Process readiness requires one complete app-server observation, exclusive bound
claims, current namespace proof and a ready private engine when requested.

Review the dependency graph and responsibility-to-source mapping: common CLI
commands use neutral admin types; service, registration, preparation, setup
sequencing and updates each have one implementation; adapters contain only
their effects/transport and genuinely provider-specific features. A textual
name scan or passing Docker regression alone is insufficient. Record concise
source locations and conformance commands/results, not a copied-code corpus.

Sharing must preserve Docker's separate strong-network realization. Review the
candidate's exact create arguments, supervisor/image binding, pre-admission
process tree, stdin lease, host policy authority, helper removal and external
runtime-user process creation against WP-010. Keep existing rejection of added
capabilities and unrecognized supervisor/restart behavior. The existing
`restricted_creation_keeps_stdin_shutdown_and_project_discovery` test and
`native_docker_enforces_the_network_policy_in_the_primary_namespace` live case
remain required alongside TC-CON-NETWORK-CONTROL-001 and
TC-ACC-NETWORK-CONTROL-001. An alternate startup mechanism cannot inherit those
results; it needs separate approved contract and evidence. Source inspection
here is not a new runtime qualification result.

Exercise the same bounded control requests and results over native Unix
and Kubernetes mutual TLS. Preserve Docker's socket/mount permissions and the
separation between control and private admin protocols. Test handshake/frame
bounds, static material loading, validity before admission and operation recovery
after an interrupted connection. Certificate maintenance occurs only through
explicit owner action; K22 supplies real authentication and revocation evidence.

Required cases: K01, K02, K03, K04, K05, K06, K13, K15, K17, K18, K20, K31. Each numbered runbook case has concrete
setup/actions, observable assertions, deadline and cleanup. PASS requires every
listed mandatory assertion; a missing implementation/credential/platform or
unverified observation is BLOCKED, not a skipped success.

## Test data and evidence

A small synthetic Git repository, fsynced canary text and synthetic private
inputs. Keep exact commands, versions, logical fixture identity comparisons,
digests/counts, bounded timings and cleanup outcomes only. Do not retain native
transcripts, copied Codex state, API dumps, real secrets or private paths.

## Automation status

These are complete test intents with executable automatic command/client/administration procedures.
All acceptance runs locally on k3d under automation.md. The checker implements
only the identified partial command checks and specification contract vectors;
missing live automation is BLOCKED, with no manual acceptance tier. Product
Rust tests and live acceptance are not yet implemented or executed; no
`automated_by` link or passing runtime claim is fabricated.


## Automatic network coverage

Execute K33-K35 for strong admission and offline-native Fresh, complete supported
origin denial, and both modes' engine authority, drift, observation loss, rebinding
and bounded exact cleanup. Use the shared traffic corpus and real model edit/test.
Preserved kernel protection during observation loss is distinct from observed
drift requiring drop-all and stop/fencing. A later stop cannot erase a failed
packet-boundary assertion. Schema/catalog validation claims no runtime result.
