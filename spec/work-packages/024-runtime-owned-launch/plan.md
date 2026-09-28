---
type: feature-plan
feature_id: '024'
title: Runtime-owned launch architecture and implementation plan
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
spec_ref: spec/work-packages/024-runtime-owned-launch/spec.md
requirements_impacted: [HLR-PLATFORM-010, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
interfaces_touched: [IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan

## Owner acceptance and entry status

The owner authorized full implementation and testing of PR #165 on 2026-09-26,
against design commit `5d5bad07403fdcbdd688ecacd5bcc05763794dc1`. This accepts
ADR-025, the specified Controller input/credential authority, default-on
publication, live/copy authentication, single-writer migration and rollback,
and the staged networking boundary. No additional service, crate, dependency,
Kubernetes implementation or paid verification is authorized. T001's full
trusted validation is the implementation entry check. It passed on
`2308be5ef9dace4fd2d266cce7ae0f32dda0087d`; T001 is complete as recorded in
`tasks.md`. The original design-only evidence below proves only
the stated design checks and file feasibility.

## Architecture and evidence basis

Read ADR-025 for ownership/alternatives and
SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH for the detailed design. This package
is the first, default-allow stage. No Docker network service or Kubernetes
provider is added. Native strong-mode behavior is regression-tested.

Source analysis used merged main
`0b9e5ad22d036f2b92d5a85b70e021c6bda5c279`, now preserved by the signed
recovery tag. These concrete seams determine the extraction:

| Current source | Finding | Change |
|---|---|---|
| `crates/spacesuit-cli/src/commands/fresh.rs` | Native template file holds a project root; worker claims Fresh/Delete and invokes common native launch/removal | Replace default-allow delegation with runtime requests; retain only the staged strong adapter |
| `crates/spacesuit-cli/src/commands/foundation/launch.rs` | `activate_prepared_project_locked` changes process working directory and mixes activation, Radio and Desktop setup | Split host preparation and client attachment from shared activation; use explicit paths |
| `crates/spacesuit-cli/src/commands/runtime.rs` | `activate_for_project_with_configuration` reads host projections, resolves/builds image and writes native operations; `apply_docker_cleanup` owns removal | Move reusable operation composition/effects and ownership records into shared core/provider boundaries |
| `crates/spacesuit-core/src/runtime_control/{contract,controller,store}.rs` | Existing admission/quota/idempotency journal delegates Fresh; backend seam has observe/stop/restart only | Extend this seam and journal; do not build another scheduler or database |
| `crates/spacesuit-provider-docker/src/runtime_control.rs` | Imports realized environments, owns bounded provider state and service recovery; rejects private-engine realization | Add runtime-owned preparation/lifecycle and exact migration; retain explicit support limits |
| `crates/spacesuit-provider-docker/src/bin/runtime_controller/server.rs` | Bounded connection handling and state owner already exist; slow lifecycle work can occupy the owner loop | One bounded executor with owner-committed state; status/cancel independent of slow I/O |
| `crates/spacesuit-cli/src/commands/foundation/controller.rs` and `spacesuit-core/src/network_control/` | Native strong enforcement holds gateway/resolver and admission lifetime | Preserve placement and semantics in this phase; call through shared launch seam |
| `crates/spacesuit-radio/src/hub.rs` and `driver.rs` | Ready and first task message are separate; Hub owns provider and environment-session credentials | Replace worker availability with runtime project capability; prepare per-creation session key and consume prepared environment |
| `images/runtime-controller/Dockerfile` | Minimal image contains Controller and Docker CLI, not a full developer toolchain | Reuse Git acquisition in the environment; prepare copied Git contexts and custom images before registration |

Do not treat moving code between crates as proof of behavior. Each extraction
must preserve the relevant existing tests before moving execution ownership.

## Footprint budget and boundaries

- Persistent processes: existing Hub and optional Controller; no new service.
  Existing native strong controller/worker remains only for strong-mode support.
- Threads: one bounded lifecycle executor in the existing Controller process.
- Stores: no new database. Extend the existing protected state volume with
  bounded published definitions, input files and explicitly provisioned secrets.
- Dependencies/crates: no new runtime dependency or crate expected. Reuse Rust
  parser, journal, provider, input and credential primitives.
- Expected source footprint: about 8-15 existing Rust files plus two cohesive
  modules for shared launch/input publication, four test targets, existing
  schemas and image/stack wiring, and the directly affected user guides.
  This is an estimate, not permission to create all those files. Much of launch
  and cleanup should move, not be copied. A new service, crate, store or generic
  framework requires a separate owner decision.
- Only concise test results and recovery instructions are retained. Test input
  trees, images and containers are disposable and ownership-labelled. Never
  register qualification fixtures in the user's real Desktop or Hub.

## Interfaces and activation delta

### Owner-directed launch recovery and ownership

On 2026-09-28 the owner reaffirmed that the Controller owns environment
management and the CLI only prepares host inputs, sends requests and connects
clients. Routing existing mutations is already authorized. Native strong-network
enforcement remains the staged exception; it does not justify a second
default-allow lifecycle owner, including for locally prepared inputs.

A failed launch reports its cause. Another `spacesuit launch` is the user's
explicit retry: the CLI uses the existing private retry request, and the
Controller reconciles the same environment and any retained effects. A lost
reply replays the saved request. A failure during that invocation is reported,
not retried indefinitely. Each explicit attempt receives its own bounded
execution window; prior failures do not impose a lifetime three-attempt or
expired-deadline lockout. Existing receipt/storage quotas still apply.
Normal confirmed removal handles an unwanted environment, including unfinished
creation. Internal cancellation is an implementation detail of stopping work;
no separate retry/cancel command or user recovery ceremony is added.

### Accepted retained mutation routing

The accepted scope preserves selected-component removal and explicit compute
reconfiguration. The current private Controller interface can preview component
selection but dispatches only whole-environment Delete; retained launch currently
resumes its applied definition and cannot apply a newly prepared rebuild.
Complete these existing behaviors with two additions to the same private v5
administration boundary, without extending the Hub/public operation vocabulary:

- **Remove runtime components:** exact runtime/project/environment, request ID,
  existing environment fence and confirmed preview authorization. Selection uses
  the existing closed `compute`, `workspace`, `codex-session`, `engine` scopes.
  Recheck the recorded resource inventory before effects, persist selection in
  the existing operation journal, and call shared scoped cleanup. Return explicit
  retained-state completion; do not report full deletion or cascade Hub/client
  registrations. Unsupported physical separation keeps the existing refusal.
- **Reconfigure runtime environment:** exact retained environment, request ID,
  existing fence, prepared definition revision and explicit force-recreate flag.
  Native preparation still builds images; the Controller consumes that image and
  approved inputs through shared launch with the exact prior resources. Preserve
  the current storage/confirmation rules, workspace/history and session identity
  where their selected storage survives. Publication alone never reconfigures.
  Retain the admitted revision and outcome across restart or lost replies.

Use the existing owner, bounded executor, journals, resource records and input
references. Do not add a service, database, dependency, generic mutation engine
or new native command. Implementation touches the existing core Controller,
Docker administration/executor, CLI routing and their direct contracts/tests.
Verify current component-selection boundaries, storage-preserving rebuild,
publication without disruption and interrupted-operation recovery. The owner
explicitly confirmed this routing on 2026-09-28 as part of the already-approved
Controller ownership. Implementation is authorized within these boundaries.

### Accepted receipt amendment

On 2026-09-27 the owner approved a bounded amendment to the unreleased v5
launch receipt: include the existing SSH user, environment/app-server identity
and generations, plan fingerprint, Codex release/digest and architecture.
These inspected, non-secret connection facts let the Hub use its existing
authenticated session protocol. This introduces no new generation mechanism,
service, store or permission and does not gate healthy client attachment on
launch configuration.

`contracts/runtime-launch.md` indexes the activated canonical interfaces.
The draft schema has been consolidated into those interfaces and removed.
The accepted activation delta is:

| Surface | Required amendment |
|---|---|
| IFC-HOST-CONTROL-RUNTIME-002 | Advance documented contract 4.0.0 and current wire 3.0.0 to coordinated 5.0.0; publish project capability, runtime-owned Fresh/session enrollment and operation status. Preserve native-strong capability explicitly. |
| IFC-HOST-CONTROL-OPERATIONS-001 | Add project register/status/unregister and operation-scoped local preparation; preserve operation-specific errors and machine envelopes. |
| IFC-CONFIGURATION-POLICY-PLAN-001 | Add `project.registration.autoUpdate` with true default and `authentication.codex.mode` (`live` or `copy`), default live when selected. Preserve host shorthand/explicit file, absent auth stays disabled, adoption preserves applied mode. Version these semantics and update public schemas together. |
| IFC-PROJECTIONS-MATERIALIZATION-001 | Add runtime-published input/credential references and exact engine-accessible live binding references using existing target claims. Promote the auth mode distinction: live is exact-file RW, copy retains one-way snapshots. Preserve ordinary RO/RW behavior and never silently substitute mechanisms. |
| IFC-BACKEND-DOCKER-PROVIDER-001 | Add prepared-input launch/reconcile/remove effects without a generic Docker request or provider blob on the Hub boundary. |
| Radio session/provider interfaces | No wire change expected; existing per-environment session and Slack New task presentation are reused. |
| Network enforcement interface | No topology or guarantee change in phase one. Do not bump it merely for calling existing code through a shared function. |

No permanent parallel v3/v5 authority. Matched CLI/Hub/Controller upgrade is
required for new operations. Existing clients attaching to a healthy environment
are not rejected based on these lifecycle versions. Old pending requests are
translated only by the one-time explicit migration, preserving IDs/outcomes.

At the activation commit amend directly affected current artifacts:
HLR-PLATFORM-008; FR-HOST-CONTROL-009-RUNTIME-CONTROLLER;
SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER; relevant projection/configuration
requirements/specs; ARC-SYS-0001; ADR-022's supersession note; affected module
README/registry descriptions; TM-RADIO-001; existing Controller/Radio test intent;
and the interfaces above. Use the new FR/SPEC as the detailed successor rather
than duplicating it across every historical work package. Do not rewrite
historical evidence or activate WP-022/WP-023. The existing active interfaces
are amended together by T001; deployed behavior remains unproven until tested.

The mount/auth activation specifically amends FR-PROJECTIONS-004-SECRETS,
FR-PROJECTIONS-005-REFRESH, SPEC-PROJECTIONS-001-MATERIALIZATION and their
direct interface/test intent so one-way/no-write-back rules apply to copy mode,
while selected live auth explicitly permits write-back. The current generic
read-only-only wording is corrected now to match existing
FR-PROJECTIONS-001-INPUTS AC-5. Do not update running-behavior user guides or
claim that the accepted auth field already works in the released parser.

## Ordered implementation

T003 provider evidence exposed Docker Desktop's Windows alias behavior:
`--mount` can create a missing source directory even with source creation
disabled (upstream [docker/for-win#11958](https://github.com/docker/for-win/issues/11958)).
Publication therefore resolves local Windows drive bindings to the WSL2
engine's `/run/desktop/mnt/host/<drive>/...` representation only after observing
that backend. Provider-native Unix sources stay unchanged. Unsupported Windows
forms, including UNC, remain explicit host-dependent bindings; native input
preparation and existing environments are unchanged. This uses the existing
private source field, not a new registry, service, grant or mount of a parent.
The publication converter validates the full replacement before updating its
manifest. Runtime availability never submits an unresolved Windows alias.
The same real fixture must prove that a missing engine source remains absent.

1. Accept the bounded design and promote its direct contract changes. Pass full
   trusted validation. Add contract fixtures/schema-negative tests before effects.
2. Extract shared launch and full cleanup using explicit inputs, store and
   backend. Keep current placement temporarily and pass existing local tests.
3. Implement atomic input/definition publication and the config flag. Prove
   redaction, races, staging cleanup and no registration side effects on workloads.
   Retain engine-accessible live bindings and add the small auth mode option
   using existing projection mechanisms; no synchronization process or service.
4. Run common lifecycle in the Controller, with nonblocking status/cancel and
   durable recovery. Exercise real Docker with generated canaries.
5. Wire CLI and Hub to it, including per-environment key enrollment, Ready/first
   message, zero-environment registration and optional client setup.
6. Implement explicit adoption, mixed strong/default-allow installations and
   rollback. Remove migrated native authority and default-allow worker fallback.
7. Complete Windows live acceptance and the automated suite; prepare exact Mac
   replay commands. Package only the changed artifacts and record unverified
   physical cells honestly. No public publication is part of this package.

See `tasks.md` for dependencies, tests and completion criteria per commit.

## Migration and rollback

1. Produce a read-only inventory using old native records plus exact Docker
   inspection: eligible default-allow, host-dependent, strong, pending, absent,
   foreign. Report resource counts/identities without credential content.
2. Before mutation, create one protected backup of the relevant native and
   Controller metadata and retained input/credential objects. Use existing
   protected backup facilities; record a redacted manifest and schema version.
   Container/volume data is not copied merely for registration migration.
3. Set an environment's migration intent under its existing lock. Stop new
   lifecycle admissions for that environment only. Observe running work; do not
   interrupt the app-server, detach clients, replace compute or rotate keys.
4. Import exact ownership/applied intent into Controller staging. Validate
   agreement against inspected resources and write the commit marker. Only
   after Controller commit, replace native authority with a Controller locator.
   The locator is not a copied runtime profile and contains no revision gate
   for attaching clients. Interrupted migration reconciles the same identity.
5. Pending or uncertain old operations must settle under their old owner before
   transfer. If they cannot, report that environment blocked; do not replay it
   or stall unrelated work. Strong environments stay with their native owner.
6. Enable new Fresh only after the project definition and all selected inputs
   are committed. Old template/path registration alone is not launchable.
7. Rollback before new effects: quiesce new admissions, verify no in-flight
   effects, restore the exact metadata backup and matched old binaries.
8. Rollback after new effects: do not blindly restore stale metadata. Under new
   code, settle operations and export the exact compatible ownership records
   for surviving default-allow environments into the checkpoint-native format.
   Verify old-code observation/attachment against the same compute. If a record
   cannot be represented, block downgrade with a precise safe reason; preserve
   current binaries/state and provide an owned backup/export. No automatic
   deletion or container-local data loss is an acceptable downgrade mechanism.

Test both rollback cases using synthetic retained workspace/history sentinels.
The signed tag retrieves code; it is not a credential, workspace or state backup.
After cutover acceptance, remove only unreferenced task-owned migration staging;
retain the protected rollback backup until the owner accepts the upgraded runtime.

## Testing and cost

The four testcase artifacts define 48 named cases, grouped into contract,
integration/recovery, security and acceptance. Assertions include actual
side effects and their absence, not just return codes. Faults cover every
durable/effect boundary with deterministic injection and real process restart.

Run Rust and Windows Docker tests locally. Default test invocations must never
contact Slack, Codex models, real registries or the user's installation.
Live fixtures have an explicit runtime namespace and exact cleanup. Live
Slack/Remote uses the owner's existing authorized account only after confirming
that its designated test project will not intercept unrelated work. No second
consumer using the same Slack Socket Mode token is started blindly.

Physical Mac execution belongs to the owner/agent on that machine. Mobile is
owner-deferred. Paid GitHub jobs, API-model charges, new registries, signing and
public release are not authorized by this plan. Existing Windows-local and
optional full-GitHub build capability remain unchanged.

The owner scoped the mount/auth amendment to C01/C07 parsing/binding assertions
and the small I15 canary file check. No AWS/AKS authentication, online Codex token
refresh, expiry/reload or concurrent-writer campaign is required. This does not
remove the existing runtime-launch A01/A02 Slack/Remote journey. Shared writable
Kubernetes credential volumes are a later design, not a phase-one test cell.

### Bounded Docker file feasibility, 2026-09-26

Against this WP-024 design checkout, used the already-local `alpine:3.22` image
on Windows Docker Desktop/Linux x86_64. One disposable container used
`docker run --detach --rm --pull never --network none --read-only --cap-drop ALL
--security-opt no-new-privileges` with three declared bind mounts: the canary
file at `/auth-file`, its temporary parent at `/auth-rw`, and the same parent
read-only at `/auth-ro`; command `sleep 180`. Only synthetic bytes were used.
Host operations were `File.WriteAllText` and `File.Move(..., overwrite: true)`;
container operations were `cat`, `printf` and `mv` via `docker exec`.
All seven checks passed: file/directory in-place visibility, file/directory
host-replacement visibility, file/directory write-back, and RO write denial.
`docker stop --time 1`/automatic removal and exact-file/empty-directory
cleanup left no fixture container or files. No real auth, project registration,
image pull/build or model call occurred. This is Docker file feasibility,
not implementation proof for the pending Spacesuit mode/Controller path or
cross-platform replacement semantics.

## Completion evidence

One `spec/reports/work-packages/WP-024/result.md` records exact source revision,
commands, case outcomes, images, cleanup and remaining external cells. Do not
invent a full-release verdict. No file is marked active merely because a
design validator passed. `goal.md` supplies the owner-activated implementation
instruction; `tasks.md` and the result ledger record its progress separately
from the design and entry-validation evidence.
