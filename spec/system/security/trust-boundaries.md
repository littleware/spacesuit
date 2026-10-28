# System trust boundaries and security data flows

## Security objective

Spacesuit gives the official Codex environment the configured development
tools while enforcing authority outside the exact resolved plan. For a plan
without an enforcement-bypass grant, Spacesuit provides a policy-containment
guarantee: within the trusted computing base below, adversarial workload code
cannot acquire authority or cross a data, control, or network boundary that
the plan does not grant. This is a required, evidence-backed product outcome,
not a best-effort description of reduced blast radius.

The guarantee does not make the trusted computing base infallible. It does not
cover compromise or defects in the trusted host, Radio Hub, Runtime Controller,
kernel, virtualization layer, selected runtime or enforcement provider, an
external-target administrator, or an explicitly granted resource. It also
does not claim payload inspection or prevent an allowed destination from
receiving or relaying content sent to it.

## Trust zones

| Zone | Contents | Trust disposition |
| --- | --- | --- |
| `Z0 owner` | The developer, explicit destructive confirmations, and owner-authored `spacesuit.yaml`. | Trusted to declare authority and destructive intent. |
| `Z1 host control` | Native input/image preparation, private administration and required strong-network admission/enforcement. | Trusted product computing base. Default-allow command invocations exit; only selected strong enforcement retains native residency. |
| `Z1H Radio Hub` | One installation-scoped unprivileged Rust Hub workload, its provider-neutral routing and authorization logic, notifications, fenced per-thread Radio-local cores, bounded delivery state, and provider credentials supplied only through restrictive Hub-only mounted files. | Trusted Radio computing base. It may reach configured providers and authenticated agent sessions, but has no container-engine socket, runtime-management credential, project workspace mount, or public listener while Slack Socket Mode is used. Compromise invalidates Radio authorization and provider confidentiality but does not directly grant runtime-engine authority. |
| `Z1C Runtime Controller` | Existing Rust Controller, private prepared project inputs, authoritative environment inventory/journal and selected engine endpoint. | Trusted default-allow lifecycle owner for CLI and Hub. Hub requests select registered identities only; no provider/session private credential, arbitrary remote engine payload or workload access to private Controller state. |
| `Z2 host resources` | Host files, authentication source, container engine, sockets, devices, services, network, and unrelated runtime resources. | Protected assets unless explicitly granted. Host administrators remain trusted outside the product boundary. |
| `Z3 selected enforcement` | Required Docker-compatible runtime, provider network boundary, namespace-scoped kernel guard installed externally, pinned short-lived setup helper during closed admission, and inspection APIs. The Z1 policy DNS and gateway participate in the same enforcement boundary. | Trusted only for the exact enforcement facts recorded for the selected cell. Physical placement in a workload network namespace does not grant workload authority: the admitted workload lacks every capability, operation, device, raw endpoint, writable state, and inherited handle that could administer the kernel guard. Unsupported or unverifiable controls block a restricted plan. |
| `Z4 managed environment` | One persistent primary environment container containing the official Codex app-server/runtime, optional upstream SSH service for Desktop, tools, project bytes, tool output, hooks, builds, services, subagents, and shells, plus any explicitly configured governed service, private-engine, registry, build, or external-target origins. | Codex and every process it causes to execute may be adversarial outside effective grants, including root inside its own container or namespace. Every process able to originate an action is a governed workload origin when an outer denial is claimed. No Z4 process may modify, replace, bypass, or attach around Z3 enforcement for a verified policy-containment plan. |
| `Z4S agent session` | The smallest Rust endpoint inside each selected environment reached through authenticated restricted SSH, reporting project/environment/app-server observations and exposing only required app-server frames plus bounded attachment/result operations. | Any authenticated connected client can command the connected environment. Client/environment age and cached lifecycle generations add no permission check. The forced command fixes the destination and bounded operations; the session receives no provider credential or runtime-engine credential and cannot expand the environment's effective plan. |
| `Z5 external systems` | Slack cloud, source remotes, model and authentication services, registries, external-target workloads and data, package services, and configured network destinations. | Outside Spacesuit lifecycle control. Slack is a provider-visible plaintext data plane with no Radio E2EE claim. Its administrators, retention, app permissions, availability, rate limits, and legal-access behavior remain upstream. |
| `Z6 caller data plane` | Official native Codex client display, Codex Desktop, caller-selected headless stdout, and owner-selected Slack native clients and private bound thread. | May receive user and opaque upstream payloads required by an explicitly selected session contract; it is not product observability. Native notifications and their delivery semantics are supplied by Slack. |
| `Z7 evidence consumer` | Operational human output, local logs, diagnostics, exports, archives, release evidence, and support-bundle recipients. | Receives metadata-only, bounded, redacted information according to explicit interface and consent. |

Provider authority is not configuration authority. A runtime default, ambient
context, local policy fragment, template, command-line option, or environment
variable cannot add a capability. The owner-authored hierarchical
configuration is the sole grant source; the provider either realizes it
exactly or rejects it.

## Policy-containment guarantee

The guarantee is conditional on observable facts, not on a named security
profile. It is computed for each exact effective plan and has one of four
closed dispositions:

- `verified`: every prerequisite below is current and every positive and
  negative test passes in the exact platform/backend cell;
- `expanded-authority`: the owner explicitly granted an authority that can
  create or reach paths outside Spacesuit mediation, so the environment may
  run but no containment guarantee is made;
- `failed`: required enforcement or a negative test produced the wrong result,
  so credentials and governed execution remain blocked; or
- `unverifiable`: coverage, inspection, health, or test evidence is missing,
  stale, unsupported, or indeterminate, so credentials and governed execution
  remain blocked.

A `verified` disposition requires all of the following:

1. The immutable plan and authority report are bound to the exact environment,
   provider, component versions, and artifact digests.
2. Every process, hook, build, service, app-server, subordinate
   private-engine workload, registry client, and owned external-target probe
   is in the governed-origin inventory before it can execute or communicate.
   The ordinary restricted realization has one persistent primary environment
   container and zero persistent Spacesuit firewall, controller, DNS, gateway,
   or mediation sidecars. A setup helper exists only during closed admission.
3. Every outward or inward network path crosses an outer, default-drop
   enforcement point that the workload cannot administer. Every non-loopback
   interface, route, resolver, gateway, network attachment, publication, and
   product control channel is inventoried and bound to the plan.
4. The full firewall denies all unmatched IPv4, IPv6, DNS, and IP-protocol
   traffic in both directions. Its negative matrix includes direct addresses,
   alternate resolvers and name-service protocols, proxies, redirects,
   tunnels, raw and packet sockets, fragmentation and IPv6 extension headers,
   source spoofing, multicast, broadcast, host/provider gateways, peers,
   private, carrier-grade NAT, loopback-crossing, link-local, metadata, and
   control-plane destinations.
5. Non-IP authority paths are denied or explicitly granted and reflected in
   the disposition. This includes Unix sockets, named pipes, vsock or
   hypervisor sockets, inherited file descriptors or process handles, shared
   IPC, container-engine and runtime APIs, host devices, namespace joins,
   writable enforcement surfaces, and external-target credentials or control
   endpoints.
6. Workload root, namespace creation, route or firewall modification, raw
   packet generation, late-origin creation, gateway failure, resolver failure,
   controller restart, and enforcement drift cannot produce an unmediated
   path. The default-drop data plane remains closed independently of the
   health controller.
7. Requested, effective, realized, inspected, and externally observed
   authority agree and installed-state comparison passes before initial credential
   delivery, Codex attachment, app-server
   session, Radio turn, hook, service, build, or subordinate workload begins.
8. The trusted admission supervisor begins with a fresh one-use nonce and
   project execution closed. The helper proves the target namespace, installs
   the atomic IPv4/IPv6 program, exits and is removed, and final capability,
   seccomp, device, interface, route, and installed-state comparison passes before
   the nonce is released. Every new namespace identity repeats the sequence.
9. Hostname grants traverse the Z1 policy gateway and resolver. Direct upstream
   rules exist only for explicit IP or CIDR grants. Controller, resolver, or
   gateway loss leaves no reachable permitted route and closes connectivity.

The following effective grants always produce `expanded-authority` unless a
future, separately ratified mediated contract proves the same boundary from
every resulting origin: a raw host container-engine socket or endpoint,
privileged mode, a host network or other host namespace, a capability or
device able to administer the host or enforcement plane, a writable
enforcement-critical host surface, an ungoverned network attachment, or an
external-target identity able to create paths outside the enforced target
boundary. The ordinary default may include raw host-engine access for
convenience. Denying that access and every other disqualifier must remain a
supported v1 choice that can obtain `verified`.

## Primary data flow

```mermaid
flowchart LR
  Owner["Z0 Owner"] -->|"typed operation + spacesuit.yaml"| Host["Z1 Host control"]
  Provider["Z3 Selected provider"] -->|"read-only capability facts"| Host
  Host -->|"immutable redacted plan"| Components["Workspace, projections, environment, network, Codex"]
  Components -->|"typed realization requests"| Provider
  Provider -->|"receipts + realized-state inspection"| Host
  Host -->|"bind exact admitted boot"| Env["Z4 Governed environment"]
  Env -->|"authenticated boot identity"| Host
  Host -->|"opaque credential handles after policy verification"| Env
  Host -->|"closed admission + short-lived helper"| Guard["Z3 Namespace kernel guard"]
  Guard -->|"verified then helper removed"| Env["Z4 Primary environment"]
  Env --> AppServer["Official Codex app-server"]
  Remote["Z6 Official codex --remote TUI"] -->|"authenticated host-loopback"| Host
  Host -->|"handshake/content gate"| Compat["Z1/Z4 controlled path-metadata boundary"]
  Compat -->|"backend byte tunnel"| AppServer
  Desktop["Z6 Codex Desktop"] -->|"key-authenticated host-loopback SSH"| SSHD["Z4 Upstream sshd"]
  SSHD -->|"official app-server proxy to managed Unix socket"| Compat
  Env -->|"ordered opaque headless payload"| Host
  Host -->|"versioned caller-requested stdout"| Headless["Z6 Headless caller"]
  SlackClient["Z6 Owner Slack clients"] -->|"message or attachment"| Slack["Z5 Slack cloud"]
  Hub["Z1H Installation Radio Hub"] -->|"ordinary DNS + outbound Socket Mode WSS/Web API HTTPS on TCP 443"| Slack
  Slack -->|"events and responses over Hub-initiated sessions"| Hub
  Hub -->|"private authenticated identity + generation-fenced contract"| Session["Z4S Restricted agent session"]
  Session -->|"documented app-server frames"| AppServer
  Session -->|"bounded attachment/result operations"| Env
  Hub -->|"bounded thread projection"| Slack
  Hub -. "registered lifecycle / Fresh only when pre-enabled" .-> Runtime["Z1C Runtime Controller"]
  Host -->|"private prepared registration and lifecycle requests"| Runtime
  Runtime -->|"owned lifecycle effects"| Engine["Z2 Docker-compatible engine"]
  Env -->|"kernel guard"| Guard
  Guard -->|"hostname grants"| Gateway["Z1 Policy DNS + pass-through gateway"]
  Gateway -->|"configured routes only"| External["Z5 External systems"]
  Host -->|"redacted metadata"| Evidence["Z7 Evidence consumer"]
```

### Flow invariants

1. Backend discovery is read-only and occurs before final plan compilation.
2. Disabled capability subtrees are structurally validated without reading
   host sources, resolving secrets, or contacting their backend dependencies.
3. The immutable resolved plan contains no secret bytes or host-private
   absolute paths and is the sole authority consumed by downstream modules.
4. All target claims are normalized and collision-checked before host reads,
   secret resolution, provider mutation, or workspace creation.
5. Provider mutation returns exact resource identities and receipts; display
   names and labels alone are never ownership proof.
6. Required readiness, realized-state inspection, and program comparison run
   before credential delivery or Codex attachment.
7. Credentials cross the host/environment boundary only as opaque handles or
   the narrowly materialized secret. They never imply a network grant.
8. Observed protection drift cuts traffic, closes admission and credential flows,
   disconnects Codex, and verifiably pauses all origins or stops compute while
    preserving every scope whose configured disposition is durable, including
    workspace, Codex session, service state, host-control journal, Hub state,
    and any durable engine or registry state.
9. Cleanup crosses the provider boundary only for exact resources whose
   immutable ownership is proven and whose durability scope was authorized.
10. Host-control, Hub, and Runtime Controller logs, diagnostics, and evidence
    carry metadata, stable typed redactions, and loss counts; they never carry
    prompts, model payloads, credentials, or user file bytes.
11. Explicit caller-selected headless stdout is a versioned data plane that may
    carry opaque upstream events and final output. It is never mirrored into
    controller observability, evidence, diagnostics, or support archives.
12. Desktop SSH terminates in the selected environment, is key-authenticated
    and exposed only on host loopback, and runs the exact upstream probes and
    official app-server proxy. Source-qualified bootstrap suppression attaches
    it to the managed app-server and exact thread. `sshd` never rewrites Codex
    commands or protocol. The controlled compatibility boundary is pass-through unless
    the locally known client platform, returned server platform, exact
    source/schema path location, and observed absolute-path syntax select one
    explicit root mapping. It changes no non-path content and retains no frame;
    a second app-server is a hard failure.
13. Radio is disabled by default. Enabling it provisions one logical
    installation-scoped Hub and binds each provider attachment to immutable
    installation, owner, project, environment, generation, app-server thread,
    and conversation identities under one active Radio-local writer lease per
    thread. That lease serializes Hub commands, events, and interactions in the
    authoritative installation store; it does not represent an official-client
    connection.
14. Every Slack connection is initiated by the unprivileged Hub through
    ordinary outbound DNS plus Socket Mode WSS or Web API HTTPS over TCP 443.
    Spacesuit publishes no DNS record and exposes no public listener, webhook
    request URL, inbound port, VPN dependency, hosted relay, account service,
    or custom client for Radio.
15. Slack app-level and bot tokens are resolved outside canonical plan
    compilation into restrictive secret files mounted only into the Hub.
    Credential bytes never enter the Runtime Controller, agent session,
    resolved plan, managed environment, app-server, project workspace,
    command arguments, environment variables, logs, diagnostics, images,
    exports, or archives.
16. Only immutable IDs in the exact binding authorize a Radio event. Display
    names, email addresses, message contents, labels, and channel names do not.
    The exact leading immutable bot-mention grammar selects a closed control
    only after identity authorization and grants no authority. Other mentions
    do not select controls. Wrong-principal, wrong-thread, shared-channel, Slack Connect,
    bot/self, stale, replayed, duplicate, edited, and out-of-order events are
    denied or explicitly reconciled before dispatch.
17. Hub authority is confined to provider routing, ordinary prompt/follow-up messages,
    read-only status, native steer and interrupt, exact Radio-job cancellation,
    bounded inbound attachments,
    and Hub-selected outbound result attachments under the unchanged
    resolved plan. A supported typed app-server question or inner approval may
    be answered only by the bound owner through a Hub-authored signed
    Slack control bound to the exact request, turn, and Radio lease, and only within
    the already frozen outer plan. Experimental request types require exact
    G8R capability proof or fail visibly. A remote event cannot name an
    arbitrary export path. No Radio content can grant a capability, alter
    configuration, approve or escalate outer Spacesuit authority,
    authorize unconfirmed or unscoped destruction, alter the selected environment, or invoke an
    arbitrary host command. Enabled remote lifecycle selects registered projects
    and environments through IFC-HOST-CONTROL-RUNTIME-002. Default-allow launch,
    management and separately confirmed deletion use Controller ownership with
    no native worker. Only private administration installs prepared definitions
    and selected credentials. Strong mode requires native enforcement/admission.
    Source-ref selection cannot replace the repository or policy. Creation has
    no prompt; Ready requires the existing authenticated session. Stop/removal
    releases actual route I/O but does not wait for agent task completion.
    Immutable ownership governs every cleanup; project registration survives.

18. The Hub uses a generated native Rust client for only G1R-proven documented
    app-server operations and has no runtime-management credential. It reaches
    the exact app-server through the private
    authenticated per-environment agent session. That session exposes only
    documented app-server frames and bounded attachment/result operations,
    opens no public listener, has no provider or runtime credential, and is not
    a general shell or protocol proxy. Official Remote continues to use the
    same app-server and thread through an authenticated host-loopback tunnel.
    The byte transport remains opaque outside bounded Z1/Z4 path-metadata
    normalization; the smallest Rust session adapter may implement required
    fencing and bounded file operations but grants no additional authority.
    No Python or TypeScript SDK, second app-server, raw-frame recorder, or
    general protocol proxy participates.
19. Provider ingestion is at least once; Hub dispatch is idempotent and
    ordered under one active Radio-local writer lease. Hub durable command/session state
    is recovery truth. Slack history and provider acknowledgement are never
    proof that local work executed, and Spacesuit makes no end-to-end
    exactly-once claim.
    Any supported client may connect to the authoritative app-server and exact
    thread without a prior disconnect or Spacesuit presence gate. Upstream may
    retain both connections or cleanly displace an earlier one; a displaced
    client can reconnect to the exact thread. App-server active-turn and
    pending-request state remains authoritative, while Radio-local fencing
    orders only Radio-originated work.
20. Radio content intentionally sent to Slack, including prompts, responses,
    questions, filenames, and attachments, is disclosed to Slack without E2EE.
    The owner must receive that disclosure before enablement. The same bytes
    never become logs, diagnostics, default telemetry, evidence, or support
    bundles.
21. A logical provider message is uniquely keyed by installation,
    conversation, and message ID. A changed digest for the same key is a hard
    conflict, not new work; delivery IDs are acknowledgement identities only.
22. No message queued while the Hub, agent session, app-server transport, or environment is
    offline executes solely because it exists in Slack. Recovery revalidates
    principal, binding, Radio lease, age, plan fingerprint, environment, session,
    and logical job identity before dispatch.
23. A restricted local environment has no ungoverned network attachment. All
    IPv4, IPv6, DNS, raw-packet, ingress, egress, peer, host, and product-control
    traffic crosses a default-drop enforcement point outside workload
    authority. Namespace-scoped kernel rules may be physically colocated with
    the primary container only after external installation and proof that the
    admitted workload cannot administer them. Workload changes to routes,
    resolver or proxy variables cannot alter that result; attempts to change
    the kernel program or create/join another namespace fail.
24. A policy-containment result is positive evidence, never inferred from
    configuration. It is `verified` only when the exact plan has no
    disqualifying grant and every origin, enforcement point, realized-state
    inspection, health observation, and bypass probe is complete and current.
25. Raw host-engine access is an explicit authority expansion. When it is
    granted, a workload can ask the host engine to create mounts, networks,
    namespaces, devices, privileged workloads, or control paths outside the
    primary environment. Spacesuit reports `expanded-authority` and never
    describes the environment as policy-contained, even if its primary
    container's firewall probes pass.
26. Host-engine mediation is eligible for verification only when it is a
    closed native Spacesuit interface, every raw or Docker-compatible transport
    is unreachable, and each child is validated, enrolled, externally
    verified, and only then started. A generic socket proxy or authorization
    plugin is not mediation.
27. The primary container uses no automatic ungated restart. Runtime restart,
    restore, namespace recreation, late attachment, provider settings drift,
    VPN/proxy/DNS/IPv6 transition, or missing event observation closes
    admission and repeats the complete proof.
28. If WP-022 is activated after G10, every source and destination remains an
    untrusted top-level agent bound by WP-021 to one exact registered project,
    and Codex task/thread. Each task has one collaboration agent identity across
    Codex updates and process/session replacement; effects use that task's
    current authenticated route. Upstream subagents have no
    independent Spacesuit message identity.
29. The Hub authenticates an agent source from its exact current environment
    route, actual qualified completed-command thread/turn/item identity and
    current permissions/membership. Supplied IDs, environment variables, paths,
    output markers and skill selection are not source authority. It accepts an
    optional human source only from the exact route-owner provider identity in
    the room's private Slack mirror,
    attributes it as human, and does not add that owner to agent membership or
    grant control authority. Slack credentials remain Hub-only.
30. Agent and owner message bodies are ordinary untrusted content. The Hub
    derives recipients only from exact current same-project direct/group room
    membership; content and provider identifiers cannot define or widen room
    identity, membership, routing, credentials, lifecycle, or authority.
    Cross-project communication remains default-deny.
31. WP-022 adds no team/task/role/vote/review/handoff/workspace state,
    permanent transcript archive, or agent/thread/workspace/environment
    migration. Slack content is not recovery state. Existing bounded room
    metadata follows its own bounded room/activation lifetime; message content
    expires under existing encrypted TTL limits. Minimal bounded non-content
    uncertainty/ordering guards may survive content expiry and disablement
    until exact settlement or confirmed task/environment deletion. Codex updates
    and process replacement preserve the task's delivery history and holds.
32. The optional collaboration worker is trusted first-party code inside the
    existing Hub container/trust boundary, not a security sandbox or independent
    memory/OOM boundary. The Hub alone authenticates, commits durable state and
    performs effects, rejecting stale generations/revisions and crossed effects.
    The Controller alone materializes the fixed release-authenticated payload
    through exact owned paths using existing engine authority. No engine socket
    or provider credential reaches an agent and no host executable is added.
33. Collaboration revocation fences new/undispatched work before skill/file
    withdrawal. Persist attempts before submission and never blindly resend
    possible input. Private mirror publication precedes agent-origin dispatch;
    client connect/read/resume and pending approval authority remain independent
    of delivery holds. Shared worker/files do not grant a disabled project access.

## Sensitive data classes

| Class | Examples | Permitted handling |
| --- | --- | --- |
| `secret` | Codex authentication bytes, Git/SSH/cloud credentials, kubeconfig content, tokens, private keys. | Opaque acquisition, restrictive owned storage, delivery after policy verification, no ordinary serialization or logging. |
| `user-content` | Managed workspace files, copied inputs, generated project files, Codex session content, prompts and output. | Remains in selected hosts/backends, explicit interactive or headless caller data planes, and configured external destinations; never product observability data. |
| `radio-provider-secret` | Slack app-level and bot tokens plus any provider refresh material. | Resolved outside canonical plan compilation into restrictive secret files mounted read-only and exclusively into the Hub. Never exposed to the Runtime Controller, agent sessions, managed environments, app-server, project workspaces, plans, argv, environment variables, logs, diagnostics, telemetry, images, exports, or archives. |
| `radio-user-content` | Slack messages, Codex questions and answers, thread responses, filenames, and attachment bytes. | Flows only through the explicitly enabled Slack/Radio caller data plane and selected environment destination; disclosed to Slack without an E2EE claim; excluded from product observability and default telemetry. |
| `radio-control-state` | Immutable binding IDs, delivery/logical-message and command IDs, per-conversation history watermark, plan/session correlation, Radio-local writer lease, queue position, delivery state, byte counts, digests, expiry, and redacted errors. | Restrictive Hub-owned durable state; sufficient for authorization, idempotency, ordering, recovery, and evidence without retaining message or file bytes beyond declared bounds. It does not record or control an authoritative inventory of official-client connections. |
| `authority` | Requested/effective capability tree, provider facts, plan fingerprint, route and engine choices. | Redacted but inspectable; immutable for a session and compared with realized state. |
| `ownership` | Environment IDs, provider UIDs, nonces, resource receipts, scope and deletion authorization. | Durable host-control or Runtime Controller state required before mutation or cleanup; the Hub holds only the bounded identities needed to route authorized work. |
| `evidence` | Probe results, versions, digests, rule IDs, lifecycle transitions, redaction results. | Metadata-only, bounded, platform/backend scoped, and retained according to the declared evidence policy. |

## Boundary failure behavior

- Invalid configuration or unsupported authority creates no resource and
  delivers no credential.
- Partial realization is inspected and reconciled from recorded intent and
  receipts; it is never treated as success or deleted by name pattern.
- ADR-013 observation loss is degraded on both backends: installed protection,
  admitted work and authenticated same-boot chat/steer/interrupt/reconnect persist.
  Block new boots, credentials and authority changes. Historical proof is not
  current; matching restored inspection returns to healthy without restart/replay.
  Replaced or unknown boot identity refuses reconnect and needs fresh admission.
- A gateway, resolver, controller, inspector, or health-channel failure cannot
  turn default drop into allow. If the provider cannot prove that failure is
  mechanically closed at the data plane, the restricted configuration is
  unsupported before launch.
- A disqualifying grant discovered after launch immediately removes any
  `verified` disposition, closes admission and credential paths, and triggers
  the ADR-013 drift quiescence procedure. It is never
  reclassified silently as an intentional grant.
- If complete pause cannot be proven for all governed origins, compute is
  stopped. Failure to prove stop is a critical uncontained condition with
  visible bounded retry and reconciliation.
- Workspace, Codex session, host-control journal, Hub state, durable service state, and any
  other scope configured durable are never reset or deleted as an emergency
  response. Credential snapshots and omitted scopes are retained unless an
  independently authorized lifecycle operation selects them.
- Slack outage, Socket Mode reconnect, Web API timeout, rate limiting, host
  sleep, Hub restart, Radio-lease conflict, agent-session or app-server transport loss, or environment
  unavailability affects Radio only. Every item reaches an explicit queued,
  dispatched, delivered, failed, expired, cancelled, uncertain, or
  reconciliation-required state; a provider retry cannot repeat local Codex
  execution.
- Radio recovery never treats Slack history as an instruction log. Stale or
  ambiguous items remain undispatched until the complete binding and local
  session state can be revalidated; expiry or manual local disposition is
  visible.
- Disabling Radio closes the Hub's provider and agent sessions, prevents new
  dispatch, releases Radio writer leases, and applies bounded spool/content
    retention. It does not stop environments or disable Controller-owned local
    lifecycle, and does not prevent healthy official-client use.
