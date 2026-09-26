---
id: ARC-SYS-0001
aliases: []
type: arc-sys
title: Module boundaries and integration patterns
status: draft
supports:
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- HLR-PLATFORM-006
- HLR-PLATFORM-007
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-OPS-004
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
- NFR-PLATFORM-SEC-003
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-17'
---

# Module boundaries and integration patterns

## Architectural shape

Accepted successor: ADR-025 and WP-024 define runtime-owned default-allow
launch, one shared lifecycle, runtime-published inputs and explicit migration.
The owner's 2026-09-26 implementation instruction activates these boundaries.
The Controller is the sole lifecycle writer for migrated eligible environments;
local-only and native-strong execution use the same lifecycle. Strong-network
enforcement stays native, and Kubernetes realization remains deferred.

Spacesuit has one command-facing native Rust launcher with internal modules and
versioned contracts, plus selected external runtime and target resources.
Module boundaries express authority, data ownership, and safe parallel
delivery. In default-allow mode the native command is ephemeral. Strong mode
uses the same binary in one private per-environment controller process for the
lifetime of that admitted environment; it owns host policy services and is not
a Radio relay or installation daemon. When the owner enables Radio, one installation-scoped
unprivileged Radio Hub runs under container restart policy. A separate
privileged Runtime Controller exists only when remote environment lifecycle was
explicitly enabled locally in advance.
The owner-approved Fresh-creation amendment additionally permits one opt-in
ordinary-user native strong-mode launch worker in the existing executable. It resolves
locally registered host/project/template inputs and invokes the common launch
flow, including the existing native network controller for strong mode. It
has no provider connection or new listener. This does not make ordinary command
invocations resident or relocate network enforcement.

```mermaid
flowchart LR
  User["Developer"] --> Host["host-control"]
  Host --> Config["configuration-policy"]
  Config --> Plan["Immutable ResolvedPlan"]
  Plan --> Workspace["workspace"]
  Plan --> Projections["projections"]
  Plan --> Environment["environment"]
  Plan --> Network["network-control"]
  Plan --> Codex["codex"]
  Workspace --> Provider["Local environment backend"]
  Projections --> Provider
  Environment --> Provider
  Network --> Provider
  Codex --> Provider
  Provider --> Docker["backend-docker"]
  Docker --> Receipts["Receipts and probes"]
  Receipts --> Host
  Receipts --> Config
  Host --> Admission["Trusted admission supervisor"]
  Admission --> Primary["One persistent primary environment container"]
  Setup["Pinned short-lived setup helper"] -->|"install + verify, then exit"| Guard["Namespace-scoped kernel guard"]
  Guard --> Primary
  Primary --> AppServer["Official Codex app-server"]
  AppServer --> Runtime["Official Codex runtime + tools"]
  Remote["Official codex --remote TUI"] -->|"authenticated host-loopback"| Host
  Host -->|"handshake/content gate"| Compat["Conditional Rust path-metadata shim"]
  Compat -->|"backend byte tunnel"| AppServer
  Desktop["Codex Desktop"] -->|"key-authenticated host-loopback SSH"| SSHD["Upstream sshd in primary environment"]
  SSHD -->|"official codex app-server proxy"| Compat
  SlackClient["Slack native clients"] --> Slack["Slack cloud"]
  Hub["installation Radio Hub"] -->|"outbound WSS + HTTPS"| Slack
  Slack -->|"Socket Mode events + Web API results"| Hub
  Hub -->|"private authenticated bounded session"| Session["environment Radio session"]
  Session -->|"official app-server frames"| AppServer
  Host -->|"ensure / inspect / register, then exit"| Hub
  Hub -. "closed lifecycle API when enabled" .-> Controller["optional Runtime Controller"]
  Controller -->|"registered projects and exact owned environments"| Docker
  Worker["optional native strong-mode worker"] -->|"bounded private claim / completion"| Controller
  Worker -->|"registered inputs; common launch"| Host
  Primary --> Guard
  Guard -->|"hostname grants"| Gateway["Host-native policy DNS + pass-through gateway"]
  Gateway --> Allowed["Exact allowed destinations"]
```

The official native `codex --remote` client owns the full-fidelity terminal
interface, and Codex Desktop owns its GUI and upstream SSH lifecycle. One
pinned official `codex app-server` and every model-launched tool run inside the
selected primary environment. Desktop's key-authenticated SSH terminates in
that environment and its official `codex app-server proxy` reaches the managed
app-server's expected Unix socket. Source-qualified bootstrap suppression keeps
Desktop from killing or starting another app-server; `sshd` does not interpret
Codex commands or protocol. The Radio Hub consumes only the exact documented
schema generated from that pinned app-server through the bounded authenticated
environment session. At a controlled host or managed environment-socket transport
boundary, a small compatibility shim
forwards initialization unchanged and uses the locally known client platform,
returned server platform, exact path-field location, observed absolute-path
syntax, and explicit root map to decide each translation. Version is evidence,
not an activation allowlist. The shim changes no non-path content and retains
no frames. It does not implement a model API, private protocol, general
protocol proxy, model gateway, or replacement TUI. Radio uses one restricted
per-environment credential on a private control path; the session exposes only
official app-server frames and bounded owned file operations and creates no
second app-server or general shell. Remote-enabled mode uses the same app-server
and Codex thread through an authenticated host-loopback tunnel whose backend
byte transport remains protocol-opaque outside that bounded metadata
normalization.
Desktop attaches to and resumes that same thread through its official proxy path.
Native launch reuses its bounded Remote bootstrap connection to register the
selected `/workspace` with the running app-server's official project API before
readiness or pairing. It preserves existing upstream project identity and name
and creates an absent project idempotently. The upstream project store remains
authoritative; this operation adds no task driver, store, or resident process
and never relocates existing tasks. Radio thread control remains in the Hub.
No Python or TypeScript SDK participates. Spacesuit operates no Radio cloud
service, public listener while Socket Mode is used, webhook request URL, VPN,
or replacement phone, tablet, desktop, or web client.

## System decomposition

| Module | Responsibility | Records of truth | Principal provided contracts |
|---|---|---|---|
| `configuration-policy` | Strict configuration, hierarchical grant semantics, backend requirements, immutable redacted plan, plan diff, and authority report | Configuration schema, source provenance, requested and resolved plans, policy reports | Configuration, plan, diff, target-claim, capability-input, policy-report |
| `host-control` | Ephemeral native commands, shared runtime-control logic, optional bounded Runtime Controller and native Fresh launch worker, identity, lifecycle, ownership, durability, locks, reconciliation, diagnostics, update, and cleanup | Project/environment identity, published/applied definitions, bounded prepared inputs and scoped credentials, native-strong registrations, Controller journal, ownership graph, resource receipts, run records | Operation, lifecycle, ownership, retention, run, lease, Runtime Controller, error, JSON/JSONL |
| `workspace` | Independent managed Git acquisition and durable workspace lifecycle | Workspace plan and state, creation selectors, materialization and export manifests | Workspace plan, state, creation, receipt, export, recovery |
| `projections` | Copied, generated, live read-only/read-write, environment, context, credential, secret, and live/copy authentication-file materialization | Projection plan, target claims, copy manifests, opaque secret and auth snapshots, receipts | Projection, target claim, secret, authentication, refresh, materialization |
| `codex` | Official release resolution, app-server artifact and generated-schema compatibility, stdio or authenticated loopback transport, bounded cross-platform path-metadata normalization, source-qualified Desktop SSH/proxy attachment, and interactive/headless session supervision | Requested selector, exact runtime, Desktop build, digests, schema fingerprint, compatibility verdict, thread and transport records | Version selection, runtime, compatibility, thread, transport, headless run/event |
| `environment` | Backend-neutral Linux image, tools, hooks, caches, services, and bounded authenticated Radio session endpoint | Environment/build plans, image artifacts, session identity/generation, hook, cache, and service graphs | Environment, image, hook, cache, service, Radio session |
| `network-control` | Derived route, DNS, ingress, gateway and publication enforcement, closed admission, plus active verification outside workload authority | Derived kernel programs, host-native gateway and DNS plans, admission and helper receipts, health and verification results | Network enforcement, gateway, publication, health, verification |
| `backend-docker` | Exact local-runtime realization for required Docker-compatible engines, including one-primary-container admission, exec/attach transport, private engines, and supported runtime security | Capability observations, provider handles, resource receipts, helper-destruction receipts, inspection facts | Shared backend implementation, local transport and network primitives, Docker capability report |
| `kubernetes-targets` | Kubeconfig seed/context/loopback-rewrite semantics and agent-driven k3d qualification | Authored kubeconfig projection intent and normal projection results | Kubeconfig projection intent |
| `radio` | Installation-scoped provider-neutral Hub, exact remote-principal authorization, multi-project/environment/thread routing, Mission Control, outbound provider connectivity, bounded dispatch, delivery, attachments, and notifications | Provider/project routes, owner ACL, environment/thread attachments, Radio-local writer fences, cursors, idempotency, bounded spool/outbox, and redacted health | Provider adapter, route, command, event, attachment, delivery, app-server driver, and health contracts |

`platform` is the cross-cutting specification scope for global outcomes,
quality constraints, platform conformance, packaging, documentation, and
release evidence. It is not an implementation module and owns no runtime data.

## Data and authority ownership

1. Only `configuration-policy` defines capability semantics and writes the
   requested or resolved plan. Every other module is a read-only plan consumer
   that emits receipts, observed facts, or evidence.
2. The Runtime Controller is the single owner of remote runtime inventory and
   its internal mutation revisions. The Hub derives lifecycle availability from
   current capabilities and persists only admitted job targets. Native client
   discovery and handover to a running compatible app-server are independent of
   Controller availability or registration synchronization.
   Only `host-control` writes canonical lifecycle, ownership, durability, and
   retention state or authorizes controller-owned mutation, reset, and cleanup.
   `configuration-policy` owns configured dispositions and each domain owns its
   state and receipts; a provider handle is never ownership proof by itself.
3. `workspace` is the sole owner of managed repository state. Host checkout
   content never enters it implicitly. `projections` cannot redefine workspace
   acquisition.
4. `projections` owns secret acquisition and materialization metadata. Other
   modules consume opaque handles and cannot log, serialize, or copy secret
   values through a plan.
5. `codex` owns pinned app-server/runtime and generated-schema compatibility,
   Codex thread correlation, and transport selection, but not authentication
   acquisition, backend resources, protocol semantics, or tools-image contents.
6. `configuration-policy` solely owns requested and effective route, DNS,
   ingress, and publication grants. `network-control` derives enforcement
   programs from that immutable intent and owns their health, receipts, and
   verification. Backends supply primitives but neither layer can add or
   reinterpret a grant.
7. Backends own provider-specific handles and observations. They cannot add a
   grant, silently substitute a mechanism, choose ambient credentials, or
   delete a resource without a controller ownership decision.
8. `radio` owns provider/project/thread routing, authorization, ordering,
   idempotency, delivery, attachment mediation, notifications, and per-thread
   Radio-local writer fences within the installation store. It cannot create or mutate a resolved plan, grant
   capabilities, approve outer escalation, access a runtime socket, or execute
   arbitrary host operations. It may invoke only the optional Controller's
   closed registered-environment lifecycle and registered Fresh-creation
   interface after explicit local enablement. Fresh requests contain only the
   project/definition revision, optional existing typed source override, exact
   operation identity and request-bound Hub session public key. Private owner
   publication supplies configuration and inputs; the Hub cannot change them.
   Native-strong requests retain their exact host/template authority.
9. Slack app-level and bot tokens are Hub-only `radio` secrets. Their closed
   `spacesuit.yaml` fields accept literals or exact `env://`/`op://`
   references, but the compiler redacts them before canonical output and plan
   construction. Resolved bytes enter only owner-controlled Hub secret files;
   they never enter agent environments, app-server, Runtime Controller, logs,
   diagnostics, exports, images, or archives.
10. Each Radio-enabled environment contains one prebuilt restricted session
    endpoint. It authenticates one stable environment identity/generation and
    exposes only bounded app-server frames plus owned attachment/result
    operations. It has no provider credential, runtime credential, lifecycle
    API, shell, or cross-environment route. `codex` owns runtime/schema
    compatibility and thread records; OpenAI owns app-server protocol behavior.
11. Codex Desktop remains an upstream client. The selected environment owns
    only the necessary upstream SSH service and remote Codex installation.
    Spacesuit may configure the source-qualified login environment, but it
    neither enumerates nor closes official-client connections for cross-client
    arbitration, and it never substitutes a forced command, wrapper, modified
    binary, or general protocol-aware relay. The
    shared bounded path-metadata compatibility boundary is the sole exception
    and remains pass-through unless the structural activation rule selects it.
12. `host-control` owns project publication, capacity reservation,
    applied definitions, bounded prepared input/credential storage and exact
    lifecycle settlement under ADR-025. These live in the existing Controller
    store for migrated default-allow environments; the native locator cannot
    become a second writer. Native-strong execution retains Fresh template
    registration and
    creation intent and exact settlement under IFC-HOST-CONTROL-RUNTIME-002.
    The worker's protected registration record is at most 64 KiB for 64
    templates. Requests/receipts remain bounded in the existing Controller
    journal and ordinary resource ownership remains in existing environment
    records. Provider content never enters either boundary. The worker calls
    the same native preparation/admission implementation as local launch;
    configuration-policy, workspace, projections and network-control retain
    their existing authority and records of truth. No second launcher,
    credential snapshot, general command dispatcher or worker network listener
    is introduced. Reboot autostart packaging remains outside this amendment.

Workspace, Codex state, credentials, copied inputs, caches, engine data,
runtime overlay, and compute remain distinct
retention scopes even when one provider stores several of them together.
Every provider-native volume is owned by exactly one environment in v1.
Spacesuit does not own or operate private registries; configured external
registries remain outside Spacesuit lifecycle ownership. The closed sharing
capability exposes only named runtime
caches, build-cache imports, and service networks; it has no shared-registry
or shared-volume leaf. Matching names, image references, or provider resources
never create sharing, and an unknown sharing field is rejected before provider
discovery or mutation. Project-specific images and instructions may provide
their own registry services without turning them into a Spacesuit lifecycle
capability.

## Global target-claim contract

Workspace, projections, Codex, environment, secrets, and product runtime paths
all publish target claims before resource creation. `configuration-policy`
normalizes them using the destination filesystem rules and performs one global
exact, case-equivalent, ancestor, descendant, and reserved-path collision
check. Declaration order never resolves a collision. A backend may reject an
unrepresentable target but cannot move or rewrite it silently.

## Global constraints

### Engineering economy and implementation language

- The architecture and implementation are simple, cohesive, robust, correct,
  and performant: they contain every mechanism required by the ratified
  contract and no mechanism justified only by speculative future use.
- Every added process, persistent component, store, interface, abstraction,
  dependency, and executable must be necessary to satisfy a current
  requirement. A smaller complete design takes precedence over a larger one;
  brevity never takes precedence over correctness, security, reliability,
  operability, privacy, or performance.
- Every first-party runtime component shipped as part of Spacesuit is
  implemented in Rust. Non-Rust repository tooling may support authoring,
  validation, build, and tests, but it neither implements nor ships as product
  runtime behavior. Data-only manifests, completions, and configuration remain
  ordinary product assets rather than executable behavior.
- Test and evidence tooling remains proportional to the decision under test
  and cannot become a parallel product, protocol implementation, persistence
  system, or source of truth.

### Configuration and grants

- V1 has no capability presets or named security modes.
- Configuration is the only grant authority. Operational inputs can select an
  environment, ref, local-only creation, output mode, or destructive operation
  only through a versioned allowlist; they cannot alter the capability tree.
- Disabled ancestors suppress every descendant. Dormant descendants undergo
  structural validation without reading host files, resolving secrets, or
  contacting a backend.
- Host container-engine access must be explicitly `deny`, `mediated`, or
  `raw`. Omission is invalid. Mediation exposes only a closed native Spacesuit
  interface and enrolls every child before start. Raw access is
  host-administrative expanded authority and cannot receive a verified
  containment verdict.
- Capability discovery precedes final plan compilation. An unsupported request
  fails before partial creation or secret delivery.

### Trust and execution

- The owner-controlled executable, owner-authored configuration, host platform,
  and selected backend enforcement are trusted as recorded by the security
  model.
- Codex and every resulting process it causes to execute, including tools,
  dependency hooks, builds, and services, may behave maliciously outside the
  granted boundary. Repository files and tool output are workload inputs, not
  independent authority.
- For a verified restricted plan, each project environment has zero persistent
  Spacesuit firewall, provider, controller, DNS, gateway, or mediation
  sidecars. The installation Hub and optional Runtime Controller are separate
  workloads, never sidecars in an agent environment. A pinned helper may join
  the final environment network namespace while admission is closed, install
  and prove the kernel guard, then exit and be removed. Every new namespace
  identity repeats this transaction before admission.
- The network guard is physically scoped to the primary container's kernel
  network namespace but remains outside workload authority. The primary
  container lacks every capability, namespace operation, device, raw engine
  path, writable state, or inherited handle that could administer it. Policy
  DNS and the TLS pass-through gateway are native host-controller components.
  Hostname traffic must use that gateway; direct upstream traffic is allowed
  only for explicit IP or CIDR grants.
- The official app-server/runtime and direct agent tools run in the local Docker-backed primary
  environment. Declared services and private-engine workloads may extend the
  effective boundary only through explicit capabilities.
- A broad engine, route, filesystem, device, or privilege grant is
  supported but visibly expands authority. It is not described as contained.
- No failed environment start can fall back to host-side Codex or tool execution.

### Authentication and secrets

- The official host Codex login produces the sole Codex authentication input.
  `projections` synchronizes only its opaque authentication file one way into
  owned environment secret storage.
- Host Codex configuration, sessions, history, logs, caches, and unrelated home
  content are not imported. Environment authentication changes never flow back.
- Credential delivery is independent of network grants and waits for every
  required uncredentialed policy probe.
- Secret bytes never appear in command arguments, portable configuration,
  resolved plans, ordinary logs, dry runs, diagnostics, generated project
  files, build contexts, image layers, exports, or archives.

### Observability and evidence

- Every operation has a stable identifier and structured error classification.
- Human output and versioned machine output derive from the same typed result.
  Machine stdout contains payload only; diagnostics use stderr.
- Evidence records include the exact revision, platform, Docker runtime,
  external target where applicable, Codex pair,
  image digest, plan fingerprint, commands, duration, result, and redaction
  outcome.
- Network audit records contain metadata-only decisions, never payloads,
  prompts, headers, tokens, or file contents.
- Radio observability records provider and local correlation IDs, byte counts,
  delivery states, retry classes, lease state, and redacted failure reasons.
  Slack messages, Codex prompts and answers, and attachment bytes remain
  explicit caller data-plane content and never enter controller logs,
  diagnostics, default telemetry, release evidence, or support archives.
- A security statement is not enforceable until a negative test proves the
  denied action fails in every applicable required cell.

### Platform behavior

- Native macOS Apple Silicon, macOS Intel, and Windows 10 x64 remain required
  host cells with their accepted Docker-compatible runtimes.
- Linux `amd64` and `arm64` environment artifacts are required. Native Windows
  does not mean invoking Spacesuit or Codex from WSL.
- Platform adapters preserve host path types until provider realization and
  reject paths or guarantees they cannot represent safely.
- Docker-compatible local engines are the current qualified control-plane
  realization. A provider-native Kubernetes realization is deferred to a
  separate owner-approved architecture and does not change the existing
  agent-operated external-kubeconfig capability.

### Radio authority and disclosure

- Radio is disabled unless the owner explicitly enables one installation Hub,
  installs a least-privilege provider app, resolves its secrets into Hub-only
  mounted files, and registers immutable provider installation/project-channel
  identities. Ordinary provider messages require no pair/bind ceremony.
- The Hub uses ordinary outbound DNS and initiates Slack Socket Mode WSS and
  Web API HTTPS over TCP 443. It opens no public listener in this mode and
  requires no webhook URL, port forwarding, VPN, Spacesuit account, cloud
  relay, or custom client. The adapter boundary keeps ingress transport
  separate so later HTTPS or Discord ingress can feed the same core.
- Only exact immutable provider, owner, project, environment, generation,
  thread, and attachment identities authorize input. Display names, email,
  prose, quoted mentions, provider-visible labels, edits, reactions, replay,
  self events, shared channels, and Slack Connect never establish authority.
- Thread authority includes ordinary turns, exact Codex status, new, fork,
  resume, archive, delete, model, effort, steer, interrupt, named cancellation,
  bounded attachments/results, and signed native approvals/questions under the
  unchanged plan. These operations use an already-running environment and do
  not require Runtime Controller authority.
- The Hub has provider/routing authority but no engine socket or other
  runtime-management credential. Each environment session has only the narrow app-server and
  owned-file contract. The optional Runtime Controller has only registered
  lifecycle authority and no provider credential/content. A lifecycle action
  is unavailable unless the owner locally provisioned that Controller first.
- One provider root conversation attaches to one exact Codex thread and one
  active Radio-local writer fence. Several threads may share one environment,
  with shared workspace disclosed. Independently writable parallel agents use
  separate environments and retained workspace/Codex volumes. A live thread is
  not moved between independent running environments.
- Any supported client may connect to the authoritative app-server and exact
  thread at any time. Spacesuit does not require a prior disconnect or block a
  connection based on client presence. Upstream may retain both connections or
  cleanly displace an earlier one; a displaced client can reconnect to the same
  thread. Installation-store fencing, Runtime Controller/environment fencing,
  Radio-local command/event/interaction fencing, and app-server active-turn and
  pending-request authority remain unchanged.
- WP-021 is owner-activated to establish this topology and owns G10. WP-022 is
  separately activated after G10 and adds communication-only logical direct
  and group rooms with one private owner-visible provider mirror per room. The
  owner may optionally post clearly human-attributed ordinary content without
  joining agent membership or gaining agent-control authority. WP-022 adds no
  assignment, orchestration, voting, review, QA, workflow, artifact handoff,
  permanent transcript store, agent/thread/workspace/environment migration,
  multi-owner RBAC, or automatic cross-project authority.
- Slack is a provider-visible plaintext data plane, not end-to-end encrypted
  storage. Enabling Radio requires explicit disclosure of Slack retention,
  administrator, app-permission, notification, attachment, and availability
  implications. Bounded Hub state and official Codex storage remain the source
  of truth; Slack history is a human-visible projection, never recovery
  authority or proof of local mutation.

## Integration patterns

### Plan and realization flow

1. `host-control` parses a typed operational request without shell
   interpolation.
2. The Docker backend publishes read-only prerequisite and capability
   observations.
3. `configuration-policy` loads `spacesuit.yaml`, applies only permitted
   non-grant operational selectors, validates global target claims, and emits
   one immutable redacted `ResolvedPlan` with a deterministic fingerprint.
4. Workspace, projections, environment, network, and Codex modules derive
   typed component requests from that plan.
5. The selected Docker backend creates the primary environment behind its
   closed admission supervisor. For a restricted plan, the pinned helper
   installs and proves the namespace-scoped kernel program and is removed;
   host-native policy DNS and gateway health plus independent negative probes
   pass before credentials or project code are released. The selected Docker
   backend then realizes the remaining local environment requests and emits
   resource receipts and observed facts.
6. `host-control` journals receipts. `configuration-policy` and
   `network-control` compare requested, realized, and actively verified state.
7. Only after readiness and required negative probes pass does `projections`
   deliver credentials and `codex` start the exact official app-server and
   release the workload admission gate.

### Radio flow

1. The owner locally enables Radio, installs the least-privilege provider app,
   resolves provider credentials into Hub-mounted secret files, and registers
   immutable installation, owner, project-channel, accepted-plan, and eligible
   environment identities. The ephemeral launcher ensures the Hub and exits.
2. The Hub establishes provider ingress/output sessions and acquires its
   exclusive installation writer fence. Events enter a bounded durable ingress
   queue with distinct delivery/logical-message identities, sequence,
   idempotency, and explicit receipt state before acknowledgement.
3. A new natural-language root in a registered project channel selects one
   eligible running environment, opens its exact authenticated session, starts
   a Codex thread, and atomically records the provider attachment. Replies
   continue only that opaque thread reference. If selection is ambiguous, the
   Hub asks through fixed UI before any app-server input. The resulting writer
   fence serializes only Radio-local commands, events, and interactions.
4. The Hub authenticates the exact provider principal, route, generation,
   action, and current target. Prose remains workload input even if it asks for
   broader authority. Ordered commands cross only the bounded environment
   session to the existing official app-server; no engine API participates.
5. The app-server returns correlated progress, exact status, model catalogs,
   terminal results, typed questions, approvals, or failures. Hub-authored
   signed controls target the exact current thread/turn/Radio fence. No documented
   behavior is approximated by parsing prose or rewriting an undocumented
   protocol.
6. The Hub records delivery truth before publishing a bounded projection to the
   attached provider conversation. Provider delivery is at least once and
   internal dispatch is idempotent; no end-to-end exactly-once claim is made.
7. Inbound and Hub-selected result attachments pass through type, size, count,
   identity, authorization, stable-source, digest, staging, lifetime, and
   cleanup checks, then cross only the exact environment session. No provider
   action or model output can name an arbitrary filesystem path.
8. If remote lifecycle was locally enabled, a signed Hub lifecycle control may
   invoke only observe or retained stop for an exact environment registered by
   local `spacesuit launch`, plus restart when it uses default-allow networking.
   Default-deny restart remains local until deferred WP-023. The Controller independently
   validates registration, generation, ownership, and idempotency. Its remote
   v3 interface additionally admits Fresh from an exact locally registered
   host/project/template revision and optional existing typed source override.
   Omission uses the configured source. The opt-in
   native worker resolves those inputs and uses common launch; arbitrary
   creation overrides remain unrepresentable. It receives no provider
   credential/content; the Hub receives no runtime socket. Fresh and Reuse
   creation contain no prompt and becoming Ready starts no model turn. The
   blank destination uses an existing attachment reservation until its first
   ordinary message creates and attaches the authoritative Codex thread.

### Codex Desktop flow

1. The host publishes an owned key-authenticated SSH endpoint on host loopback;
   the upstream SSH server terminates inside the selected primary environment.
2. The exact Desktop build performs its shipped remote path/version probes.
   The login environment exposes only the source-qualified bootstrap-suppression
   setting and the managed `CODEX_HOME`; no forced command or wrapper exists.
3. Desktop executes the official `codex app-server proxy`, which attaches to
   the managed app-server's expected Unix socket. Codex Desktop owns the GUI
   and application behavior; Spacesuit remains byte-transparent except for the
   bounded path-metadata normalization selected by handshake and content.
4. CLI, Desktop, Remote, or Radio may connect without a prior-client disconnect
   or Spacesuit handoff ceremony. Upstream may retain both connections or
   cleanly displace an earlier one. A displaced client can reconnect and read
   or resume the exact stored thread on the authoritative app-server. A second
   app-server, stale process generation, unintended new thread, host tool
   execution, or command interception fails.

### Communication style

- In-process module calls are synchronous, typed, cancellation-aware, and use
  explicit error enums. Long operations report structured progress and retain
  a journaled operation ID.
- External CLIs and provider APIs are invoked without shell interpolation.
  Machine-readable provider output is required when available; human output is
  never a stable parser contract.
- V1 needs no general internal event bus. Lifecycle events are append-only
  journal records for recovery and observation, not an eventual-consistency
  integration mechanism. Radio's provider-facing asynchronous boundary uses a
  dedicated bounded durable queue and does not become a general product bus.
- Retries are bounded and classified. Controller-owned operations carry stable
  idempotency keys; user hooks and external operations declare retry and
  compensation semantics rather than being assumed idempotent.
- Cancellation stops at documented safe points. It never converts an unknown
  partial mutation into success or deletes durable state as cleanup.

## Failure and recovery

- Every mutating controller step records intent before mutation and a receipt
  after observation. Missing receipts lead to inspection and reconciliation,
  not blind repetition.
- Resource ownership uses immutable IDs and exact recorded labels. Names and
  prefixes are display information, never cleanup authority.
- Failed plan validation creates no resources. Failed realization exposes the
  exact partial owned set and safe retry, reconcile, or remove actions.
- Existing managed workspaces and copied snapshots are preserved across
  ordinary restart and reconnect. Recreation is explicit and transactional.
- Transport loss disconnects visibly and follows a bounded reconnect contract;
  it cannot cause host-side Codex execution or a second app-server fallback.
- Provider outage, host sleep, network loss, rate limiting, ingress reconnect,
  Hub/session/app-server loss, or generation advance moves each Radio item into
  an explicit queued, dispatched, delivered, failed, expired, cancelled, or
  reconciliation-required state. Duplicate delivery never dispatches a second
  command, and uncertain provider acknowledgement is reported as uncertain
  rather than success. Runtime Controller loss blocks only lifecycle mutation.
- If Radio is unavailable, ordinary local official Codex operation remains
  usable. No work executes merely because it accumulated at a provider while
  the Hub or target environment was offline; queued work is
  reconciled against identity, Radio lease, age, environment, plan fingerprint, and
  session state before any dispatch.
- If a component that enforces a claimed denial becomes unhealthy or
  unverifiable, block new starts, attachments, and credentials; disconnect the
  active client; and verifiably pause every governed workload origin or stop
  its compute. Preserve durable state and resume only after health, inspection,
  and required negative probes pass under the unchanged plan.

## Deferred and optional backend candidates

WP-021 realizes the Hub, environment-session, and bounded Runtime Controller
contracts on local Docker-compatible engines. A provider-native Kubernetes
realization is deferred and requires a separate owner-approved architecture and
work package. This does not change the kubeconfig projection that lets an agent
operate an external user-managed cluster.

Matrix, end-to-end encrypted transports, custom Spacesuit clients, HTTPS Slack
ingress, Discord, and other Radio providers are separately deferred. WP-022
specifies only bounded same-project direct/group communication through Hub
logical rooms and private owner-visible Slack mirrors after G10, including
optional clearly human-attributed owner participation without agent membership
or control authority. It does not provide cross-container agent, Codex thread,
workspace, or environment migration. Mission/task
orchestration, assignments, scheduling, roles, voting semantics, review, QA,
rework, handoff, integration, workspace coordination, multi-owner RBAC, and
cross-project/cross-host teams remain deferred under SCOPE-041.

## Notes

- This architecture remains draft until its detailed interfaces, controls,
  requirements, and tests complete trace coverage and owner review.
- Module-internal component designs belong in later ARC-MOD and SPEC artifacts.

## Selected-environment deletion amendment (2026-09-08)

The owner activated separately confirmed Delete of one registered environment
in WP-021. Module ownership and trust boundaries remain: Radio owns owner
confirmation, exact routing, authoritative drain and bounded result delivery;
host-control owns Controller admission and the existing native worker's common
full removal flow; the provider owns exact resource observation/removal.
The closed v3 operation and private Delete claim/completion extend the existing
Runtime Controller seam. One bounded pending claim uses its existing journal.
The existing native worker and environment cleanup records are reused; there
is no added process, store, listener, dependency or cleanup implementation.
Controller/Hub/native state must confirm full cleanup before Deleted. Only the
selected environment's owned data and registrations are removed; project and
other environment registrations remain. Default-deny restart is still WP-023.
