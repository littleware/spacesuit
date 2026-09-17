---
type: feature-research
feature_id: '022'
title: D1 bundled native collaboration plugin design
status: draft
created: '2026-09-17'
updated: '2026-09-17'
---

# D1 design: Bundled native collaboration plugin

Deliver optional agent collaboration as a **bundled native Rust worker managed by the existing Radio Hub, plus a tiny native command and selected skills for agents**. The plugin supplies collaboration behavior; the Hub remains responsible for authority, durable state and delivery.

This document captures the D1 implementation direction from [issue #91](https://github.com/littleware/spacesuit/issues/91). It supplies the detailed design and test intent needed to freeze the packaging, loading, ownership, activation, recovery, upgrade and reclamation contracts in T001. Room/configuration/provider details are included where they constrain D1. The work package still delivers the implemented and qualified feature; this document does not replace that outcome with a requirements-only exercise.

**Status and scope.** This is a draft implementation design within WP-022. [plan.md](plan.md) owns decision status: D1 has not been runtime-qualified or closed. D5's agent interaction mechanism has bounded feasibility evidence; it does not establish an implemented collaboration feature or G11 acceptance. Production implementation still requires accepted WP-021/G10, separate WP-022 activation and completion of T001. This draft does not freeze executable protocols, select unmeasured numeric limits or change implementation gates. T001 must reconcile and version the necessary shared contracts before T002.

The result must support useful peer input to existing work, while keeping ordinary Spacesuit and Radio independent of collaboration readiness.

**1. Product constraints to preserve**

| ID | Required behavior |
| --- | --- |
| D1-R01 | Ship the complete first-party collaboration payload with the normal Spacesuit installation. Enabling it requires no additional download/install, build tools, image rebuild, provider authorization or project-selection ceremony. Existing authorized Radio configuration supplies the provider/owner; this does not invent credentials for an unconfigured installation. |
| D1-R02 | Default off, with explicit per-project opt-in and enabled Radio as a prerequisite. Package presence, a registered agent, an incoming message or Radio enablement alone cannot activate collaboration. Radio parent disablement suppresses it. |
| D1-R03 | Keep collaboration implementation and exclusive dependencies out of every default runtime image and default executable. Permit only necessary, bounded generic configuration, lifecycle, storage and adapter integration in core. An always-linked implementation behind a flag does not meet this requirement. |
| D1-R04 | A never-enabled installation/project creates no collaboration runtime payload copies, processes, images, containers, volumes, tools/skills, room UI/state or periodic work. Installed archive bytes and bounded core integration bytes are the explicit remaining cost. |
| D1-R05 | Reuse the existing Hub registry, authenticated environment sessions, provider boundary, durable metadata and encrypted delivery storage. One authority and one record of delivery outcomes; no separate collaboration database, transcript archive or independently authoritative service. |
| D1-R06 | Keep project meaning and shared collaboration logic provider-neutral. Participant responsibilities, goals, instructions and skills are project-supplied data. Qualify Slack first; Discord and Matrix remain future adapters. |
| D1-R07 | Enabling, disabling or replacing the collaboration worker must preserve agents, their work and histories, ordinary Radio, and unrelated projects. Creating/enabling the plugin does not create rooms or agents or start continuous model execution. |
| D1-R08 | Preserve unrestricted supported-client connect/read/resume of the same authoritative task during active work, approvals and delivery uncertainty. Collaboration activation must not require an agent/app-server restart, conversation migration, idle window, prior-client disconnect or handover lock. |
| D1-R09 | Recover partial activation, worker failure, upgrades and interrupted cleanup automatically within finite bounds. Revocation takes effect independently of skill/file withdrawal. Resource sharing never enables a project implicitly. |
| D1-R10 | Implement shipped first-party runtime behavior in Rust, using stock Codex and Spacesuit-controlled changes. The selected path requires no MCP service, new collaboration hook, upstream change, patched Codex, private API or upstream automatic dispatch queue. |

**2. Components and ownership**

```mermaid
flowchart LR
    A["Agent: selected skill and native command"] -->|"Authenticated execution events"| H["Existing Radio Hub"]
    H <-->|"Private versioned stdin/stdout"| P["Optional collaboration worker"]
    H <-->|"Existing provider boundary"| S["Slack / future providers"]
    H -->|"Receipt and advisory input over existing environment session"| A
```

| Component / owner | Responsibility |
| --- | --- |
| Platform release packaging and installer | Build and ship the worker, tiny agent command, skills/resources and integrity manifest as owned installation artifacts. Bind them to the release; remove/update them through the existing installer ownership model. |
| Configuration-policy | Resolve effective project enablement, parent suppression, selected settings/context and revision. The ordinary configuration application lifecycle triggers activation/reconciliation. Exact fields, defaults and refresh triggers belong to D2. |
| Host-control/backend-docker | Materialize the verified installed payload into the selected existing runtime using current engine authority. Record owned resources and support interrupted activation/removal. No engine socket or engine authority is added to the Hub or agent. |
| Existing Radio Hub | Supervise the optional child; supply authenticated current route/configuration facts; serialize and persist accepted transitions; perform provider/session operations; retain delivery outcomes and uncertainty fences; reconcile owned lifecycle resources. |
| Optional worker, logically owned by radio | Interpret collaboration settings and state; implement participant/room policy, membership, admission decisions, lifecycle, budgets and next-step decisions. No independent store, provider connection or delivery authority. |
| Agent command and selected skills | Teach and execute the D5 request/receipt interaction using the existing generic execution tool. No provider credentials, room database, direct agent network or background agent-side process. |
| Existing driver/session/provider adapters | Normalize runtime execution identity, receipt transfer, advisory input, mirror operations and typed outcomes. D6 freezes only the necessary extensions. Provider credentials stay within the Hub/provider boundary. |

The worker is trusted first-party code within the Hub's trust boundary. A child process provides lifecycle and failure separation; it is **not a security sandbox against a malicious plugin**, especially when it shares the Hub UID/filesystem. Do not claim stronger isolation than the deployment provides.

**3. Payload and release design**

Ship a small complete bundle alongside Spacesuit:

- One native collaboration worker executable.
- One substantially smaller native agent command executable, so an agent environment does not receive the entire worker merely to send/read a receipt.
- Selected built-in skill/resource files; project-specific roles and guidance remain supplied data.
- A closed manifest identifying the plugin, producing Spacesuit release/build, runtime target, protocol/state compatibility and every owned artifact's digest, size and intended mode.

Current Hub and managed agent runtimes are Linux containers. Package Linux x86_64 and arm64 payloads with the supported host distributions, including Windows/macOS installers. Select by the actual destination runtime architecture, not the host OS/CPU. Freeze the exact Rust target, linkage/libc compatibility and supported host/runtime matrix before implementation; do not assume a binary built for one target works in another.

Use the existing release authenticity/integrity chain. A checksum from an independently replaceable manifest alone is not release authenticity. Do not introduce an independent plugin updater, marketplace, arbitrary configured executable path or third-party plugin discovery framework.

Use a fixed first-party payload identity and closed artifact allowlist. Validate compatibility and all sizes/digests before executable exposure. Reject malformed manifests, unknown/duplicate entries, unsupported targets, escaping paths, unsafe archive entries, links/special files and unexpected content. Interrupted extraction must leave only owned staging, never a ready executable selected by filename alone.

Keep the worker implementation in separately built code that is not linked into default binaries. Shared contract code in core must remain the minimum needed for the host boundary; moving all room logic into a nominally shared crate would defeat the packaging requirement. Use build/dependency and shipped-artifact inspection to prove exclusion.

Stage immutable, digest-named payload directories. The exact paths are specification work; use a fixed owned subtree rather than user-controlled search paths. Bound both the active generation and temporary upgrade/staging generations, then collect unreferenced copies. Do not accumulate one permanent copy per project or update.

**4. Runtime topology and physical placement**

Run **one persistent optional worker per existing Hub**, shared by all effectively enabled projects. The first valid enabled project starts it; the final project release stops it. Eligible native command invocations are short-lived processes in their own agent environments, with separately bounded concurrency.

The worker runs as a child inside the existing Hub container, using private stdin/stdout pipes. It adds no listener, network service, image, container or named volume. Standard error is bounded and redacted; standard output is protocol-only.

The reviewed Hub deployment has a read-only root, dropped capabilities, no-new-privileges, and non-executable `/run` and `/tmp`. The intended placement is an ownership-proven directory in the existing writable Hub state volume. Verify executable staging/start/removal under those actual restrictions. Do not relax the root filesystem, temporary mount security or engine separation just to make loading convenient.

A privileged host/backend action must transfer installed bytes through a bounded authenticated installation path. The current Hub admin request limit is 16 KiB: do not assume an executable fits the existing ordinary admin body or simply remove its bound. Select the smallest explicit materialization operation that preserves existing authority. Likewise, define owned helper/skill deployment into running eligible environments; arbitrary shell execution or a generic attachment path is not an implicitly authorized executable installer.

Activation operates on a running Hub and existing conversations. It must not need container recreation to add a mount. Account for subsequently registered environments while a project is enabled and for environment retirement/replacement without silently granting replacement identities membership.

An enabled worker can wait on its pipe without polling. Lifecycle deadlines are scheduled by existing Hub facilities. After final disablement and owned cleanup, no plugin process/timer/poller remains solely to wait for re-enablement.

**5. Narrow Hub–worker contract**

The conceptual operation is:

```text
bounded project state + authenticated event + current facts
    -> proposed state transition + bounded actions + next deadline, if any
```

This is a semantic sketch, not an already supported wire schema. Freeze one small, closed, versioned protocol over the private pipes. It should carry only:

- A compatibility handshake identifying payload/build, protocol and state-format support.
- Request correlation, activation/worker/configuration generations and the expected state revision.
- Exact Hub-authenticated project/source/route identity and current authorization facts needed for the event.
- Bounded relevant project/room state, event content or owned content references, and host-supplied time.
- A bounded proposed state transition, required existing provider/session/storage actions, typed rejection/failure, and any necessary future deadline.

The plugin owns collaboration policy; the host must not duplicate the complete room engine. The Hub still checks current identity, enabled state, generations, revision and permitted operation boundaries before committing or dispatching. A worker response cannot grant cross-project access, bypass Radio disablement, widen source identity, select arbitrary files/commands, or invoke unrelated controls.

The Hub is the sole writer. A response calculated from an obsolete revision cannot overwrite current state. Serialize accepted room/configuration/membership transitions and persist admission before acknowledging it. Persist a delivery attempt before any potentially mutating provider/app-server submission. Report actual effect outcomes back to the worker to determine subsequent transitions.

Do not expand this seam into a general orchestration engine or arbitrary effect execution language. Reuse the existing provider/session/storage operations with only the extensions the collaboration contract requires.

Worker requests must not synchronously block Hub owner/admin, provider or ordinary Radio progress. Freeze bounded input/output/frame sizes, queue/concurrency limits, per-project fairness, response deadlines, shutdown deadlines and restart limits. Fail explicitly on incompatible handshakes, malformed/oversized output, closed pipes, crashes and timeouts. A response is never authority merely because the child produced it.

The child has no independent authoritative timers, disk state or side effects. Supply time and operation outcomes as inputs so state transitions are reproducible and fault tests can control the clock. Loss/restart of the child must not lose an admission or create permission to resend uncertain work.

**6. Data of record and lifetime**

| Data | Owner and treatment |
| --- | --- |
| Installed payload and manifest | Existing installer ownership; retained while Spacesuit is installed. Immutable runtime copies have separate ownership and cleanup. |
| Effective project settings and activation generation | Existing configuration/Hub registration boundary; sufficient to fence stale calls and recover desired state. |
| Room identity, members/generation, scope, mirror coordinates and lifecycle | Collaboration-interpreted bounded records held authoritatively by the Hub; no second database. |
| Accepted message identity/digest, immutable deadline, recipient snapshot/FIFO positions, publication and delivery outcomes | Existing bounded Radio metadata and encrypted content storage, extended explicitly where required. |
| Worker memory and pending computation | Disposable; reconstruct from authoritative current state after restart. |
| Deployed helper/skill/receipt and payload ownership | Existing lifecycle ownership records, with precise destination, digest/generation and collectible status. |
| Residual delivery uncertainty after disablement | Minimal bounded existing Radio route/recovery metadata, retained only as needed to prevent duplicates or later input overtaking an unresolved attempt. |

Derive shared ownership from authoritative enabled-project registrations. Do not maintain an independent reference counter that can drift after a crash. Compute demand from current effective configuration plus genuinely pending cleanup obligations; leftover files are not activation intent.

Distinguish message retention, room lifetime, participant lifetime and plugin activation lifetime. A turn ending, a message finishing and a project disabling are different events.

No collaboration transcript archive, role store or recovery from provider history is introduced. Preserve encrypted content treatment and existing storage/queue bounds; any required capacity change needs an explicit measured specification, not an implicit unlimited extension.

**7. Agent-facing behavior inherited from D5**

Preserve these established design constraints while specifying D1/D6:

1. A selected skill teaches the existing generic execution tool to invoke the tiny native command with a closed, bounded, canonical request. The command emits a machine frame with the matching request and a fresh attempt nonce, then exits.
2. Radio consumes only a qualified successful completed command-execution event. Source comes from the authenticated current route and actual runtime thread/turn/item identity. Environment variables, payload-supplied IDs, paths, marker text and skills do not authenticate a sender. Reject ordinary output, user-shell events, wrappers/composed commands, truncated/mismatched frames and unsupported command representations.
3. After durable admission, Radio stages a short attempt-specific receipt through the existing authenticated session transfer. A second bounded command reads it. The first command must not wait for admission that can only be observed after its completion; neither command waits for another agent's model.
4. Identical logical requests retrieve the original admission; changed reuse conflicts. Correlate receipt, nonce, logical ID and digest. Persist receipt publication attempts because existing attachment staging is create-only. Replay must neither readmit nor blindly stage the same file again. A missing receipt permits an identical request with a fresh attempt, not a new logical message.
5. Agent-origin provider publication precedes recipient dispatch. Use a distinct normalized advisory-input operation that maps to stock `turn/start`, preserving ordinary owner-job correlation and existing owner/control semantics.
6. Advisory input may join an active turn or start one while idle. It cannot answer/clear/bypass approvals or cancel work. A successful input submission is not proof of model consumption or task completion. Explicit peer sends control what crosses the room; private owner-task output is not automatically mirrored.
7. Persist before dispatch and never resend after possible submission without a guarantee that it did not occur. Record delivery-unknown when exact supported evidence cannot settle the attempt. Preserve per-recipient ordering holds; timers, reconnects, new leases or transcript text matches cannot clear uncertainty.
8. Clear such a hold only with positive exact-attempt settlement or authoritative retirement of the old app-server process generation. Do not force a restart or cancel owner work to clear it. Other recipients remain independent; supported clients can connect/read/resume throughout.

Existing evidence used stock Codex 0.153.2 on Linux x86_64, real unchanged Radio SSH/environment-session code, a deterministic fixture and a separate live-model exchange. It established the selected source/receipt/current-turn path, including a pending approval, a second client and lost-acknowledgement handling. The tested command representation was Linux Bash with literal encoded JSON, not a portable raw-argv guarantee. It did not qualify this installed plugin, all hosts/shells, production Hub crash/writer/group behavior, or live Slack.

D3 must freeze skill/context publication and withdrawal. Initial availability was demonstrated by a subsequent normal turn, not instantaneous mid-request injection or automatic idle-agent wakeup. Withdrawal/re-enable used explicit supported skill refresh. Historical instructions can remain; backend revocation is mandatory.

**8. Activation and readiness**

Use the ordinary launch/configuration application and registration lifecycle; no separate user plugin-start/install/authorize step or new host watcher is implied.

The intended sequence is:

1. Resolve the actual project's existing identity/provider binding and effective Radio/plugin configuration. Parent-off or omitted/false opt-in has no activation effects.
2. Validate required selected inputs, provider capabilities, payload integrity/compatibility and destination runtime target. Keep collaboration readiness distinct from ordinary Radio readiness.
3. Record activation intent/generation and resource ownership; materialize complete verified payloads in owned staging and publish only a complete generation.
4. Start/handshake the single compatible worker if necessary. Recover existing enabled projects from Hub state without replaying uncertain effects.
5. Prepare only eligible registered environments and selected skills/context; confirm usable native request/receipt and driver capabilities before advertising availability for those participants.
6. Publish the corresponding ready generation. No automatic room or agent creation.
7. On partial failure, expose a typed capability/participant-specific unavailable state, revoke incomplete exposure, and reconcile owned partial resources. Other projects that remain valid keep working.

Readiness is per effective project/participant binding, not inferred globally from a worker PID. Freeze how partial participant readiness is represented in D2/D3; it must neither advertise a broken route as usable nor widen membership to an available substitute.

**9. Disablement, shared ownership and cleanup**

Disablement first fences new admissions and undispatched operations under a new effective generation. Stale worker replies, command events, helper invocations and old skills then fail regardless of file removal timing.

Withdraw selected guidance and owned helper exposure, settle operations that have already crossed their dispatch fence honestly, close/collect local room routing according to D4, and release only proven-owned resources. Do not claim that already submitted input was retracted.

Disabling project A preserves project B's registrations, worker availability, payload references, pending outcomes and agent work. The final project release stops/reaps the child and removes unused deployed payloads/helpers/skills/receipts and collaboration scheduling allocations. Retain the installed bundle for future enablement.

An unavailable environment or lifecycle owner leaves an explicit bounded cleanup obligation. Freeze retries, deadlines and how unavailable time affects them. Do not report full cleanup while owned resources remain unreachable, and do not retain a permanent worker merely to watch for re-enablement or an uncertain input settling.

Local cleanup must not reconnect a disabled provider or depend on deleting Slack history. Collected rooms disappear from active Spacesuit navigation; retained provider posts are historical and cannot recreate authority. Late events never resurrect rooms or replace retired agent identities.

Preserve only the bounded Radio metadata still needed for safe delivery fencing after content expiry/disablement. Re-enable must not erase these guards or replay old work. A never-enabled project has no such records; previously used pending safety/cleanup metadata must be accounted for explicitly rather than hidden behind a zero-state claim.

**10. Upgrades and failure recovery**

Payloads are released with Spacesuit. Freeze an explicit qualified compatibility relation among installer/payload, active Hub host protocol, state format and driver/session versions. Release identity is necessary, but matching a version string is not sufficient integrity or compatibility evidence.

Stage and verify a replacement before switching. Fence old results, stop/reap the old worker, and run at most one authoritative worker. Preserve all admissions, outcomes, recipient holds and current effective permissions. Bound overlap of old/new files and remove obsolete owned generations.

A worker-only replacement can preserve a running Hub only when the new payload is compatible with that Hub. A whole Spacesuit update that requires a Hub upgrade follows the existing product upgrade lifecycle; this design does not claim arbitrary releases can hot-upgrade without restarting the Hub. No agent/app-server restart or client handover restriction is introduced for plugin activation.

Freeze state-format migration/rollback support explicitly. Before commit, a failed replacement may retain a compatible prior generation only under current authorization. After committing a new state format, do not silently downgrade to a reader that cannot interpret it. Incompatibility makes collaboration unavailable while preserving recovery state.

| Failure point | Required consequence |
| --- | --- |
| Missing, corrupt, wrong-target or incompatible installed payload | Typed collaboration-only failure; no partial skill/command readiness, arbitrary binary selection or widened compatibility. |
| Crash/interruption during transfer/extraction/publication | Owned staging is recoverable/collectible; incomplete bytes cannot become ready; normal reconciliation never creates duplicate authoritative workers. |
| Timeout, malformed output, pipe closure or worker exit | No uncommitted transition/effect becomes authoritative; ordinary Radio continues; bounded restart/recovery reconstructs current state. |
| Hub crash after admission but before receipt | Logical retry returns the durable admission; no new message identity or duplicate effects. |
| Crash around provider publication/app-server dispatch | Preserve separate publication and per-recipient states; possible submission is not blindly repeated. Provider uncertainty and possible display duplication remain distinct from recipient at-most-once input. |
| Configuration/revocation while a worker computes or an action waits | Stale generation/revision is rejected and undispatched work stops. Already-fenced in-flight outcomes settle honestly. |
| Failure during upgrade or cleanup | Resume from current desired state, owned receipts and durable outcomes; never revive disabled configuration, lose uncertainty guards, overwrite unowned files or damage another project. |

Memory/output limits and supervision must be qualified in the actual unprivileged container. Do not claim kernel-level memory/OOM isolation merely because the worker is a separate process sharing the container's resource boundary.

**11. Resource budgets to freeze**

Structural limits of the intended design:

| Resource | Bound |
| --- | --- |
| Collaboration implementation/exclusive dependencies in default runtime images or binaries | Zero; separately measure permitted generic integration. |
| Additional plugin images, containers, named volumes, network listeners or databases | Zero. |
| Persistent collaboration worker | At most one per Hub while enabled/performing bounded shutdown; zero after final cleanup. |
| Never-enabled runtime payload copies, initialized skills/tools, room UI/state or periodic work | Zero. |
| Payload copies while enabled | Shared per runtime target/generation where possible; helper/resources only in eligible environments. Exact count/byte bounds required. |
| Agent command/receipt wait | Short-lived and bounded; no wait for peer model completion. |
| Post-disable retained material | Installed bundle plus explicitly bounded Radio safety/cleanup metadata/history; no idle plugin runtime after cleanup. |

Before closing D1, measure and set numeric ceilings for:

- Compressed installation bytes, unpacked worker/helper/resource bytes, per-target packaging, and default-image/binary/dependency delta.
- Idle/peak worker RSS, helper peak RSS, threads/processes/file descriptors and bounded input/output buffers.
- Enabled-idle CPU/wakeups, activation/handshake latency and host-operation latency under plugin load/failure.
- Protocol frame, request/response, state, encrypted content, pending action and log limits.
- Live/staging/upgrade disk bytes and retained generations.
- Helper concurrency, receipt lifetime/wait bounds, restart/backoff limits, shutdown and cleanup deadlines.

Report baseline, measured value, chosen ceiling, supported environment, units, measurement method and failure behavior for each budget. Unknown is not unlimited. Separate installed footprint, default-runtime integration, active usage and post-cleanup residue. D4 supplies aggregate room/traffic/fanout/queue limits; avoid conflicting budget systems.

**12. Observable acceptance scenarios**

These IDs are local scenario references within this work package, not new independently approved FR/TC artifact IDs. T001 must map them into TC-ACC-RADIO-004, TC-CON-RADIO-004 and TC-SEC-RADIO-005 as appropriate, with precise Given/When/Then conditions and numeric bounds from the finalized specification.

| ID | Setup/action | Required observable result |
| --- | --- | --- |
| D1-A01 | Inspect a normal release install and every default runtime image/binary with collaboration never enabled. Repeat with Radio off and ordinary Radio on. | Complete installed payload exists; exclusive implementation/dependencies are absent from default artifacts; no initialized plugin resources or background work; ordinary launch/Radio pass their baseline journeys. |
| D1-A02 | Enable a valid existing project while its Hub, agent conversation and another client are active. | Automatic target selection, verified staging, one worker, eligible skill/helper exposure and successful native request plus separate admission receipt on the same conversation. No download/build/rebuild/restart/new auth or project selection. No eager agents/rooms. |
| D1-A03 | Leave another project unconfigured while a neighboring project enables collaboration. | No skill/context/participant exposure, state creation or authority granted to the disabled project; active project's payload cannot authenticate its commands. |
| D1-A04 | Enable two projects concurrently; retry the same activation after interruption; disable one. | Exactly one authoritative worker, current project registrations and deduplicated shared payloads; second project continues, without a drifting reference counter or duplicate worker. |
| D1-A05 | Disable the final project, including while requests are pending. | Immediate fencing; stale commands/results rejected; owned allocations collected within the qualified deadline; child reaped; no plugin watcher/timer left. Preserve ordinary Radio, work/history and required delivery guards. |
| D1-A06 | Disable Radio while provider/environment access is unavailable, interrupt cleanup, then restore the responsible lifecycle component. | New work remains fenced; local cleanup needs no provider reconnect; unavailable resources remain visibly pending until ownership-proven cleanup resumes; installed bundle and unrelated resources survive. |
| D1-A07 | Re-enable with changed configuration on existing conversations. Replay old events, receipts, worker replies and instructions. | New generation and refreshed exposure work; old authority cannot revive; previous uncertain delivery is not resent or forgotten. |
| D1-A08 | Supply wrong-target/missing/corrupt/incompatible payloads, forged manifests, unsafe archive entries or unowned destination files. | Deterministic typed failure before readiness; no code execution, escape, overwrite, permission widening or ordinary-Radio outage. |
| D1-A09 | Run staging/loading/removal against the actual hardened Hub configuration on both supported Linux architectures and supported host/backend cells. | Operations succeed within existing filesystem/capability/mount constraints, without new mounts/container recreation or Hub engine access. Unsupported cells fail explicitly. |
| D1-A10 | Kill/hang the worker, close pipes, send malformed/oversized replies and saturate its bounded queue. | Uncommitted effects do not occur; response/restart/resource limits hold; Hub admin, ordinary provider traffic and unrelated agent/client work continue within defined service bounds. |
| D1-A11 | Crash at each durable boundary: activation intent, staging, ready publication, state commit, receipt stage, provider publish, dispatch attempt and acknowledgement. | Recovery preserves acknowledged admissions and known outcomes; no duplicate authoritative worker or recipient input; possible submissions become/retain delivery-unknown; owned staging is collectible. |
| D1-A12 | Revoke/change configuration or membership after the worker receives a snapshot and before commit/dispatch. | Stale revision/generation cannot commit or send; accepted recipient snapshots do not expand to newly added members; already-fenced outcomes remain accurate. |
| D1-A13 | Lose an input acknowledgement, restart worker/Hub transport, disable/re-enable, and send later input to the same recipient. | No resend; required per-recipient ordering hold survives; time/text matches cannot clear it. Other recipients and client connect/read/resume remain available. |
| D1-A14 | Replace with a qualified compatible payload; inject failure during replacement and at state-format boundaries. | At most one authoritative worker; preserved state/fences/current permissions; bounded old/new files; explicit supported rollback or unavailable outcome. No unsupported downgrade. |
| D1-A15 | Exercise active-turn advisory input and pending approval while another client connects/resumes. | Existing task identity/work retained; peer input neither cancels work nor resolves approval; no idle/disconnect barrier. Worker lifecycle never controls client ownership. |
| D1-A16 | Register/retire environments during enablement, or make one eligible environment unavailable. | Readiness describes exact usable participants; owned helper/skill resources follow actual environment lifecycle; no silent identity substitution, cross-project exposure or false global readiness. |
| D1-A17 | Execute a useful direct exchange and a group exchange through live Slack after full WP-022 implementation. | Owner-visible private mirror before agent-origin dispatch, correct exact recipients and attribution, separate receipt/delivery facts, useful advisory outcome, bounded room collection and preserved history. Provider-independent fixtures do not substitute for this acceptance. |
| D1-A18 | Measure installed/default/active/cleanup footprints under normal use and bounded overload. | All frozen numeric budgets hold, including generic-core overhead and encrypted recovery metadata; final cleanup leaves only expressly retained installation/history/safety material. |

Use deterministic clocks and fault injection for contract/recovery cases. Verify actual commands, receipt consumption and recipient input, not just a handshake, PID, exit code or successful API response. Include negative source-binding and cross-project tests, ownership-safe cleanup and unchanged ordinary Radio journeys.

Record concise versioned evidence with redacted counts, state transitions, timing, byte/process inventories and dispositions. Do not retain real credentials, private content, raw user transcripts, bulk prototype output or unnecessary binaries. Disposable feasibility code is not production automation or a permanent parallel implementation.

**13. Specification work still required**

| Decision area | Concrete output still needed |
| --- | --- |
| D1 packaging/loading | Exact artifact layout/manifest/targets/linkage, trusted integrity path, installer changes, bounded materialization into Hub and running environments, ownership records, host–worker wire schema and supervision, supported upgrade/migration policy, numeric measured footprint and recovery deadlines. |
| D2 configuration | Closed field schemas/defaults/precedence, real-project binding, enabled-project registration/application triggers, eligibility/allowed operations, parent suppression, revision/fencing and partial-readiness behavior. |
| D3 participants/context | Exact identities/replacement behavior, bounded descriptions/discovery/availability, selected context/skill paths, freshness/revisions/missing inputs, safe publication/withdrawal on existing conversations. |
| D4 room lifecycle | Consultation versus sustained-session scope; direct/group create/reuse concurrency, membership generations, close signals, idle/absolute expiry, aggregate creation/traffic/fanout/queue/retry budgets and numeric cleanup deadlines. Prevent loops and close/recreate churn. |
| D5 integration | Preserve the qualified mechanism and honest evidence limits above; complete production fault/concurrency and supported-shell/host qualification. |
| D6 adapters/contracts | Necessary versioned native request/receipt, completed-execution attribution, advisory input, payload/skill transfer, provider mirror/owner-input capabilities, typed errors and privacy/publication recovery semantics. |

Keep Slack coordinates opaque to shared policy. The initial mirror is one Hub-authored root thread in the existing project's private communication channel. Room membership does not create a stronger provider access boundary than that channel's membership. Owner input is ordinary advisory text from the exact authorized owner, not membership mutation, approval or control. Future providers must meet equivalent privacy/visibility/attribution capabilities, without sharing Slack's UI structure. Enabling one adapter must not stage/load unselected adapters or exclusive dependencies.

Excluded scope remains: built-in architect/manager roles, task orchestration/approval/veto/workflow engines, automatic agent provisioning, cross-project/cross-provider communication, workspace/environment/thread migration, direct agent networking, a marketplace/general extension platform, an independent plugin updater, a permanent collaboration database/transcript archive, and Discord/Matrix implementations.

**14. Delivery checklist and completion**

- [ ] Reconcile this design with current canonical WP-022 and its direct FR/SPEC/ADR/interface/test artifacts; preserve implementation gates and establish exact ownership.
- [ ] Run a bounded disposable feasibility screen in the hardened Hub: actual payload transfer/start/handshake, crash/timeout, two-project sharing, existing-environment deployment, disable/re-enable, compatible replacement and final cleanup. Cover target architecture differences; publish only concise facts and remove owned scratch resources.
- [ ] Freeze D1 schemas, trust/ownership/state transitions, compatibility, error outcomes and all numeric budgets; incorporate necessary D2–D4/D6 decisions. Leave unsupported or failed cells explicit.
- [ ] Once T001 and canonical implementation gates are satisfied, implement installation/default-off isolation first, then activation/supervision/ownership, then D5 agent integration and failure/upgrade/cleanup recovery.
- [ ] Complete the provider-neutral room implementation and Slack qualification under WP-022, including useful outcomes and client handover/approval invariants.
- [ ] Map real automation to the canonical test intents, run required checks and provide supported-release/runtime G11 evidence.

D1 design closure requires evidence that the loading/lifecycle approach works and a complete testable contract; recording this design and passing schema validation do not establish closure. Implementation completion additionally requires all applicable acceptance cases and no regression to ordinary Spacesuit/Radio.

**15. Implementation anchors and canonical references**

The source inspection used Spacesuit commit [`3ab364ef00c42f24fc0e4cc49dcd22ab006494eb`]([historical revision]). Refresh these anchors against the implementation branch before editing:

- [Hub container topology, hardened mounts and existing state volume]([historical revision]).
- [Default Radio image build]([historical revision]), [default environment image]([historical revision]), and [workspace/dependency boundary]([historical revision]).
- [Installer-owned file list and transaction model]([historical revision]#L54), [Windows packaging]([historical revision]), [macOS packaging]([historical revision]), and [release workflow]([historical revision]).
- [Backend Hub administration/materialization boundary]([historical revision]#L525) and [exact Hub container verification]([historical revision]#L13202).
- [Hub runtime and bounded admin operations]([historical revision]), [Hub state]([historical revision]), and [encrypted delivery spool]([historical revision]).
- [Existing Rust process supervision]([historical revision]#L146) and [authenticated environment-session/receipt transfer]([historical revision]#L31).

Canonical references by repository path/ID. Supporting artifacts remain subject to the repository's specification storage policy; the published WP files are a bounded design handoff, not a change to the complete tree's publication policy:

- `spec/work-packages/022-agent-collaboration/{spec,plan,tasks}.md`; `plan.md` owns D1–D6 status and the 2026-09-16 D5 evidence.
- `spec/modules/radio/requirements/fr/FR-RADIO-012-COLLABORATION.md` and `spec/modules/radio/specs/SPEC-RADIO-004-AGENT-COLLABORATION.md`.
- ADR-019 (minimal native Rust runtime), ADR-021 (optional collaboration), ADR-023 (client continuity/handover).
- HLR-PLATFORM-009; FR-CONFIGURATION-POLICY-007-RADIO; NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002.
- IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001.
- UC-AGENT-COLLABORATION-001; TC-ACC-RADIO-004 (installed/useful journeys), TC-CON-RADIO-004 (contracts/recovery/lifecycle), TC-SEC-RADIO-005 (authority/isolation); G11.
