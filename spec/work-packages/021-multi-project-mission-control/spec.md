---
type: feature-spec
feature_id: '021'
title: Radio control plane and multi-project Mission Control
status: review
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-07'
modules_touched: [platform, configuration-policy, host-control, environment, codex, radio, network-control, backend-docker]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
requirements_impacted:
- FR-CONFIGURATION-POLICY-001-CONFIG
- FR-CONFIGURATION-POLICY-007-RADIO
- FR-RADIO-001-BINDING
- FR-ENVIRONMENT-005-RADIO-SESSION
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-008-RADIO
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
- FR-RADIO-002-SLACK-SOCKET
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-005-ATTACHMENTS
- FR-RADIO-007-LIFECYCLE
- FR-RADIO-008-MISSION-CONTROL
- FR-RADIO-009-CONCURRENT-AGENTS
- FR-RADIO-010-CATALOG-CONTROLS
- FR-RADIO-011-NOTIFICATIONS
- HLR-PLATFORM-008
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
use_cases_impacted: [UC-MISSION-CONTROL-001, UC-RADIO-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Radio control plane and multi-project Mission Control

## T019 bounded Slack gap recovery

The owner authorized this amendment, implementation, end-to-end qualification,
merge and installed Project A rollout under the existing WP-021 gates. Recover from
the last verified per-thread position to a fixed upper boundary established
when live intake resumes. Preserve unfinished intervals and committed pages
over Hub restarts. A later outage adds coverage after the original interval.
A newer live prompt remains eligible for ordered delivery. Slack's reply-read
retry deadline applies across attached chats for the same app and workspace
and survives Hub restart. Other methods remain usable.

## T019 Slack follow-up delivery (2026-12-05)

Send ordinary owner text to the attached active Codex turn immediately by
default. An idle chat starts its next turn. The owner can explicitly queue a
text follow-up with `@spacesuit queue <text>`. Codex owns that pending entry
and its contents, order, edits, removal and promotion across clients. The Hub
records Slack delivery identity. An acknowledged entry never needs a second
Hub scheduler or a replay of its original text. Existing attachment staging
and typed question/approval responses keep their own admission paths.

## T019 long-lived Slack task conversations (2026-12-03)

The owner authorized implementation and installed qualification under WP-021's
accepted entry gates. A chat continues across any number of retained Slack
replies, native turns and simultaneously open Codex questions. Slack owns
provider history and Codex owns the current request and accepted answer.

On reconnect, keep the route available, persist accepted inputs before
acknowledgement, and resume recovery from a confirmed chronological boundary.
Process further pages fairly and preserve original dispatch order across live
and recovered messages. Distinguish incomplete recovery, provider access loss
and genuinely missing history. Budget exhaustion yields or retries.

An exact open question can be selected from its original Slack card or paged
Home list after cache eviction, authorization expiry or Hub restart. Verify
the active request when opening and submitting. Issue a fresh short-lived
submission only after a verified opening. Expired submissions stay expired.
Handle blocking server requests on their live upstream request and async
questions against their active native turn. Both surfaces close the answered
question, while siblings remain available. Approval authority stays separate.

For an asynchronous question, each distinct user message accepted by Codex
is part of the conversation. When Desktop and Slack answer concurrently,
preserve both native items in their recorded order, even when the question
ID or answer text matches. Observing an answer closes the question once.
Opening or submitting a form after Spacesuit observes resolution is stale.
An exact Slack redelivery retains its original disposition across restart.
Blocking server requests and approvals keep their single-response semantics.

Use ordered confirmed native delivery checkpoints plus outstanding receipts.
Preserve existing current-format attachments and uncertain operations across
atomic compaction and restart. Never replay completed work or skip previously
unseen messages. Scope earlier transient-display rules in this package to
approvals wherever they would make an open question unavailable.

## Per-project Slack progress preference (2026-11-19)

The owner approved a separate **Show Codex progress in Slack** control in
Mission Control project detail. New project registrations start with progress
off. Existing registrations keep full commentary until the owner changes it.
The setting applies when Radio first observes a completed assistant commentary
item. Turning it on resumes future commentary. Reconnects and preference
changes must not backfill previously skipped items. The owner can change it
during a turn. Prompts from native clients, all parts of final answers, active
turn controls and actionable requests keep their existing delivery and mention
rules. Native Codex history and Desktop display every supported message.

## Owner-directed full conversation delivery (2026-11-16)

The owner requires all user messages and assistant replies in each attached
native task to appear in its Slack conversation, regardless of whether input
originated in Desktop, CLI, iPhone Remote or Slack. This supersedes the
September 6 suppression of assistant commentary in task conversations.

Given an attached task, when any supported client supplies user input or Codex
completes an assistant message, then deliver its original text with truthful
speaker attribution in that same provider thread. Include enabled commentary and every
final response, preserve message order, and never substitute an activity summary.
Recover available native history on first attachment and reconnect without
starting work. Suppress an echo only when native client-message identity proves
that the original input is already represented by the same Radio job. Identical
text with distinct native identities remains distinct. Compaction and other
internal activity are not user messages or final answers.

Notification selection controls deliberate owner mentions, not conversation
completeness. Native history remains authoritative. Only delivery identities and
digests extend the existing journal; message bodies use the existing expiring
encrypted outbox. Existing storage/transport limits fail visibly, never report
successful complete delivery after dropping text. Split long text losslessly.


## T019 asynchronous Codex questions (2026-11-27)

The owner authorized this extension, implementation and end-to-end qualification
under WP-021's accepted entry gates. Given a live Codex task with a structured
async question, its owner can select an offered option or enter an original
answer in Spacesuit. Codex Desktop shows the accepted answer in that same chat
during the active turn. Both clients close the exact answered question. An
answer from Desktop also closes its Spacesuit control. Other pending questions
stay actionable. Ordinary Slack text follows the current Slack follow-up delivery rules.

## Issue 180 structured questions (2026-10-07)

The owner authorized full implementation and testing, including the bounded
question-contract extension on 2026-10-07, under this package's accepted entry
gates. Given ordinary Default-mode Radio work, when Codex requests structured
input, then the exact owner sees its actual text, choices, descriptions and
permitted alternative answer in Slack task/Home controls, answers explicitly,
and the agent consumes that answer in useful continuation of the same task.
Default YOLO and explicit configured/saved permissions remain intact. Both
attention-enabled policies mention the owner; Off preserves actionability.
Unqualified/malformed requests still fail safely, but an unsupported-only result
cannot satisfy this increment. Retained current-format state remains readable
without identity or digest changes. T019 owns implementation, automated guards,
real Slack Web and physical-phone observations, and concise separate publication,
mention and push evidence. Unobserved required behavior remains incomplete.

The owner approved checkpoint G's Stop/Delete simplification on 2026-09-24:
teardown cancels unfinished work through runtime shutdown, without waiting for
task completion, approvals or delivery. T018 removes automatic per-task
interruption/Idle proof while retaining actual Hub I/O release, exact authority,
saved Stop data, selected Delete cleanup and uncertain-command non-replay under
the existing accepted entry gates.

The owner approved checkpoint E's bounded session/reply recovery correction on
2026-09-24. Given a successful app-server send after sustained polling/output,
when its reply is polled, then no cumulative session allowance may prevent the
read. Session v3 retains only the latest sequential response. Given lost native
acceptance but an existing durable command ID and thread, when that exact ID
uniquely identifies a native turn, then recover its state/result without replay;
otherwise preserve visible uncertainty. T017 owns this correction and matching
Hub/base image qualification under the existing accepted entry gates.

Checkpoint E qualifies T004's existing Settings and ordinary formatted-reply
behavior on Slack Web; physical mobile remains owner-deferred checkpoint F.
A live textual Stop request produced two identical selection notices because
Slack's message and app-mention deliveries used different transport identities.
Given duplicate representations of one authorized logical Stop or Restart
message, when the Hub presents selection guidance, then reuse one stable notice
identity while acknowledging each transport delivery separately. Preserve the
existing selection-only behavior and provider-delivery uncertainty. This is a
bounded correction under FR-RADIO-006-DELIVERY, with no interface or authority
change.

The September 24 checkpoint B/C qualification exercises existing Scenario 7 and
T007 without changing the product contract. Its bounded evidence and remaining
cells are recorded in the [package result](../../reports/work-packages/WP-021/result.md#lifecycle-interruption-and-retry-verification-2026-09-24).

Checkpoint D qualifies the existing registered Fresh creation, retry and
cancellation contract through T009/T010. Its explicit-branch check exposed a
shallow clone that tracked only the repository default and could not set the
selected branch's upstream. Given a supported non-default branch and shallow
acquisition, when Fresh prepares its workspace, then checkout the exact resolved
commit on that branch with its ordinary origin upstream before declaring Ready.
Correct only the existing Docker Git initializer under FR-WORKSPACE-002-REFS;
no requirement, authority or interface changes.
[Its result](../../reports/work-packages/WP-021/result.md#fresh-retry-and-cancellation-verification-2026-09-24)
distinguishes live Windows/Slack observations, deterministic coverage and
remaining qualification cells.

## Issue 113 retained-result recovery correction (2026-09-22)

Given an authenticated same-route reconnect proves the exact previously
dispatched turn, when its plan or driver observation has refreshed, then keep
observing that turn and deliver its proven result without replay or interrupt.
This recovery does not authorize any other waiting command under changed
authority. Preserve exact provider, project, environment and thread ownership.

## Context and problem statement

The first Radio implementation proved real Slack-to-Codex control and manual
same-thread continuation, but placed
provider connectivity, runtime access, and one
project binding in a resident native `spacesuit` process. That topology cannot
securely support several projects or optional remote lifecycle.

WP-021 implements the owner-approved correction in `ADR-022`: one
installation-scoped unprivileged Radio Hub, a private authenticated session to
each agent environment, and a separately privileged optional Runtime
Controller. It also supplies the multi-project, multi-thread Slack Mission
Control behavior originally assigned to this package. The owner activated this
package on 2026-08-29; deferred physical-macOS release proof remains a final
gate, not an implementation entry condition.

## Goals and non-goals

The release client-continuity replay found that an unchanged native launch
recompiled a time-bound plan and replaced the Radio route while its original
app-server was still running. Recovery then interrupted the active Radio turn.
Under T013's existing independent-client contract, ordinary repeated launch
must reuse the exact verified realization when configuration, selected image,
projected inputs, runtime and ownership remain current. Rebuild, changed inputs,
missing processes and actual lifecycle transitions retain normal activation
and safety checks. Concurrent clean client disconnects must record compatibility
against current matching state without overwriting another client's metadata
or accepting a replaced realization. No public contract or durable format changes.

The remaining release recovery qualification includes T016: a retained
conversation can be unavailable while its environment and other conversations
are healthy. Given a valid correlated upstream rejection of an exact thread
read/resume, preserve that conversation's reference and work, report its
unavailability, and keep other/new work usable. Keep the existing public error
code, transport/identity protections and data of record. This bounded correction
adds no public operation, persistent format, process, dependency or store.

The owner's 2026-09-19 release-completion instruction authorizes T015: finish
inbound attachment staging and recovery. Given a verified attachment already
present in the exact owned inbox, a fresh stage request with identical content
must verify and reuse it, including after Hub restart. Changed or unsafe files
must fail visibly before dispatch without overwriting or deleting the existing
entry. Implement session v2 and the coordinated migration in its IFC under the
existing accepted entry gates; retain request replay and runtime authority.

Native qualification includes the installer failure path. Given existing
running shared services, when verification temporarily stops them for retained
state backup and a later step fails, then the backup scope restores their exact
pre-existing container IDs and reports the failure without claiming launch
success. Native lock contention must be investigated with bounded metadata;
an unavailable or empty owner observation does not identify the historical
lock holder. Diagnostic mode performs no build or installation and does not
change service state. The first 2026-09-18 Windows run failed before launch;
the subsequent instrumented run passed first/repeated launch with environment,
Radio and remote lifecycle Ready and unchanged identities between launches.
This completes that native launch cell, but does not identify the original
competing process or establish a product correction for the contention.

On 2026-09-17 the owner explicitly approved replacing duplicated lifecycle
registration with one Controller-owned runtime inventory and independent client
connections. Implement the correction in T013; validate its canonical amendment
before source changes under the existing accepted entry gates. Given a running
owned compatible app-server, connecting or handing over clients must succeed
without Controller registration synchronization. The Hub consumes current
capabilities for mutations and preserves exact pending job fences on migration.

The owner's 2026-09-17 correction requires independent Controller connection
handling under the existing WP-021 authority. Given stalled Docker/recovery
work or a slow client, when another client connects, then health and quota
remain responsive and accepted registration waits for its real result without
a lock-contention failure. Fresh/Delete wait expiry and disconnect still
remove availability independently. This changes neither the wire contract nor
the single authority for durable state; the precise bounds and test intent are
in SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER and TC-CON-HOST-CONTROL-002.

The owner activated a bounded direct Codex Remote pairing amendment on
2026-09-04. The authoritative phone route must reach the existing environment
app-server without Desktop running. It supports launch-time pairing and later
authorized Slack pairing, private short-lived code delivery, retained
enrollment/reconnect, explicit required strong-network egress, and exact-thread
continuation across clients. The implementation plan is recorded in
`docs/project/remote-pairing-plan.md`. Earlier Desktop-mediated observations
do not establish this new acceptance cell. Kubernetes controller realization
remains deferred; the feature itself adds no host-resident component.

On 2026-09-04, after direct enrollment and manual code issuance succeeded, the
owner deferred phone acceptance until using their intended account and
explicitly authorized full implementation and available validation meanwhile.
This permits the bounded implementation PR without that manual cell; it does
not mark phone control, client switching, or retained phone reconnect as passed
and does not accept the package's final qualification gates.

Retained relaunch must preserve Codex-refreshed authentication when the host
seed source is unchanged. New or missing authentication is seeded; a changed
source or explicit authentication refresh still applies that selected source.
This reuses existing projection versioning and adds no credential store.

### Goals

- Complete the owner-authorized 2026-09-10 provider v4 continuation reviewed
  in PR 86. Preserve existing commands and owner workflows through strict
  provider-neutral records, signed lifecycle selection and adapter-owned
  native rendering. Upgrade retained state without losing identities,
  deduplication, pending delivery, history or uncertain outcomes. Follow the
  explicit version/migration/rollback policy in this package's plan and keep
  the installed services carrying the owner's phone session running.

- Apply the owner's 2026-09-05 interface amendment to the existing Radio
  projection: attention-first Home, Needs you/All work/Projects navigation,
  compact objective-based Task rows, truthful pending-request and Reply ready
  states, direct exact-conversation links, and progressive disclosure. This
  bounded increment changes no module boundary, process, store, dependency,
  lifecycle authority, or normalized provider/app-server interface. The broader
  requested interface work remains separately tracked; this increment is not
  a completion claim for remote environment creation or deletion.
- Extend that bounded Home increment with direct Answer/Review for existing
  pending questions and eligible inner approvals. Present actual available
  normalized request text through native controls, require explicit selection
  among multiple requests, and reuse existing exact-authority response actions
  with app-server first-response-wins. Keep display content transient in the
  existing driver pending entry, with explicit aggregate bounds and a maximum
  24-hour lifetime from its own initial in-memory admission. Preserve baseline
  upstream replay/recovery and correlation issuance; Home only joins current
  core authority. Display expiry removes no request metadata, and missing
  content remains visible as unavailable. This adds no public
  interface, store, retention extension or new approval semantics.
- Keep the common feature behavior in shared Hub/Radio code so future Discord,
  Matrix and other clients need only a small transport, identity, native
  presentation and delivery adapter. Preserve workflow parity through the
  closest supported surfaces and explicit capability limits; this direction
  does not activate additional provider implementations in this package.
- Add the bounded 2026-09-06 project-notification preference: the authenticated
  registered owner can select Off, Needs attention or Attention and completion
  in project detail, even without a ready environment, task or Runtime
  Controller. Save only the selected project's existing policy, retain Needs
  you attention under Off, and preserve running work and pending requests.
  Exact current project/provider authority and a durable control revision
  reject stale and replayed selections before mutation. This changes no public
  interface, store, process, progress-delivery behavior or event classification.
- Apply the separate 2026-09-06 routine-progress amendment (superseded for completed messages on 2026-11-16) from the approved
  interface design: repeated progress updates the existing bounded Home
  projection and stages no new conversation reply. Preserve exact event
  validation, final answers, actionable requests, active-turn controls and
  existing durable delivery/retry, including previously staged progress.
  Remove the private controller progress buffer; add no public interface,
  dependency, process, store, persistent field or replacement status card.

- Add bounded current descriptive project/task context and the original event's
  reason to existing notification presentation. Reuse exact current route and
  native task facts through private render inputs; preserve durable source,
  chunk partition, delivery identities, retries, expiry and controls. Missing
  labels are explicit and never invented or replaced by opaque IDs. Native
  overflow preserves existing delivery and remains an unmet contextual-preview
  qualification case. This adds no public interface, migration, store, process
  or dependency and does not complete the separately pending full-response work.
- Apply the bounded 2026-09-06 ordinary formatted-reply amendment: deliver
  complete original supported final text directly in the attached conversation,
  with native headings, lists, code, tables, links and authorized images/files.
  The owner approved the minimal native policy on 2026-09-06: Slack owns
  Markdown interpretation; formatting crossing message boundaries may change,
  and a part containing raw Slack control syntax is shown as explicitly
  labeled literal original text. Split mechanically only when native limits
  require, preserving every source character and its order without a parser
  or reconstruction of Markdown structures. Keep summaries and a separate
  reader outside this increment. The
  existing 65,536-character normalized final-text bound remains an explicit
  unresolved completeness limit; this increment changes no IFC or scalar bound.
  Preserve durable envelope/job/command/presentation identities. Changed
  rendering uses distinct deterministic provider-part IDs; no deduplication ID
  may identify a different source slice or partition. Prefer draining old output before an
  upgrade; retained output may repeat under the at-least-once guarantee.
- Keep ordinary `spacesuit` commands ephemeral while one separately packaged
  Rust Hub owns provider connectivity, routing, notifications, and bounded
  delivery state. The owner-approved Fresh launch worker is a separate opt-in
  ordinary-user mode of the same native executable.
- Apply the owner's Fresh/Reuse creation amendment: create first, then send
  prompts after Ready. New task defaults to an independent Fresh environment;
  Reuse explicitly selects an exact ready existing environment and discloses
  shared files. Creation forms contain no prompt, readiness starts no model
  turn, and there is no startup prompt buffer. A blank conversation uses the
  existing attachment reservation until its first ordinary message creates
  and attaches the actual Codex thread.
  The owner's 2026-09-08 handoff amendment uses one exact Ready reply's precise
  provider message timestamp as the immutable early-input boundary and preserves
  prior confirmed boundaries and exact recovery of pending root-edit attempts.
  Fresh reuses common native launch from
  an exact locally registered host/project/template mapping. Each new launch
  reads current `spacesuit.yaml` at that registered path, then applies its
  configured source or an existing typed ref override. An actual retry launch
  or relaunch reads current YAML too; a running session keeps its applied
  configuration during Refresh, reconnect and registration recovery. Preserve
  one allocated environment and exact owned workspace through startup,
  cancellation and recovery. Publish its directly affected versioned
  interfaces and test intent before implementation.
- Implement the requested live Settings modal as a bounded T004 increment.
  Read the exact thread's current model/effort and live ordered catalog, apply
  choices independently through existing driver operations, and report success
  only after authoritative confirmation. Native choices carry only genuine
  Hub-authored opaque authority. One checked per-thread Settings revision and
  at most one pending authorization record in the existing Radio state bind
  durable single-use admission and later dispatch to the same current target.
  Opening or closing the view changes no setting and requires no active turn.
  Add no public action, provider implementation, process, store, dependency or
  general migration mechanism. This intermediate implementation does not
  establish full provider-v4 conformance or waive its current contract; the
  remaining identity/action/presentation normalization is separately open.
- Keep the Hub's private local administration and state-commit path responsive
  independently of blocking provider, agent-session, app-server, or Runtime
  Controller I/O, without adding another service or store.
- Keep provider credentials and runtime-engine authority separated: the Hub
  never receives engine authority, each agent environment receives only the
  exact authority selected by its project configuration, and the Runtime
  Controller retains separately provisioned authority for its closed lifecycle
  interface. Default-allow may permit raw host-engine access;
  strong/default-deny rejects raw host-engine access before mutation.
- Authenticate each environment through a private, generation-fenced session
  exposing only required app-server and bounded file operations.
- Represent `RuntimeId -> ProjectId -> EnvironmentId -> CodexThreadId ->
  ProviderAttachmentId` explicitly; container and pod IDs are observations.
- Let Slack start, fork, resume, archive, delete, steer, interrupt, inspect,
  and continue Codex threads in an existing environment without a Runtime
  Controller. Any CLI, Desktop, Remote, or Radio client may connect to the same
  authoritative app-server and exact thread without first disconnecting or
  coordinating with another client.
- Deploy the Runtime Controller only when remote environment lifecycle is
  explicitly enabled; allow observation and retained stop of environments
  registered by local launch, plus restart for default-allow environments.
  Default-deny restart remains local in v1 and is deferred to `WP-023`.
- Keep one Slack Socket Mode connection push/event-driven for as long as Radio
  runs, including when no environment exists, so the Hub can accept later
  provider events. With no registered environment or retained lifecycle
  profile, it performs no history read, agent-session, app-server, or Runtime
  Controller call. A registered but unavailable retained environment may
  accept an exact inspect event, or an eligible default-allow restart event,
  without idle polling. After terminal failure of a remote Stop it may accept
  a fresh currently authorized owner Stop without reopening ordinary work.
- Before local or remote Stop/Delete mutates compute, fence the exact Hub
  route and release its live worker's current I/O/services. Runtime shutdown
  terminates unfinished work; task Idle/completion, per-task interrupts,
  approvals and Slack deliveries are not preconditions. Active, archived,
  deleted and unavailable tasks cannot block teardown. Preserve saved Stop
  data and exact selected-data Delete cleanup, without false task success or
  uncertain-command replay. Held controls require current target/route
  validation. Pending reflects the actual runtime operation.
  A successful local relaunch exact-registers and revalidates the route before
  work resumes.
- Make full local environment removal cascade through the exact environment's
  Hub routes, threads, attachments, bounded artifacts, Hub-owned SSH identity,
  and Runtime Controller registration. The cascade is idempotent and fenced by
  the recorded environment, route, and profile generations, including when the
  Hub route is already absent but its Controller inventory remains.
- Support several independent environments for one project while using the
  literal `default` instance whenever `--session` is omitted.
- Preserve exact Codex-owned thread recovery over retained workspace and Codex
  volumes without replaying an uncertain turn.
- Provide one mobile-first Slack App Home, one default project channel per
  project, one Slack root thread per Codex thread, and per-project
  notifications.
- Realize the Hub/Controller separation on supported local Docker-compatible
  engines across Windows, macOS, and Linux hosts.

### Non-goals

- A Spacesuit cloud service, public Hub endpoint, transcript database,
  distributed broker, operator, CRD, or interpreted product runtime.
- Live migration of a Codex thread between independent running environments or
  shared writable workspace/Codex storage.
- Remote arbitrary images, commands, mounts, networks, devices, privileges,
  or unscoped/unconfirmed destructive cleanup. The owner's 2026-09-08 amendment
  permits separately confirmed Delete of one exact registered environment
  through the existing native removal flow; whole-project deletion is excluded.
- Remote environment creation outside an explicitly enabled registered Fresh
  host/project/template and configured-source or typed-ref selection. Arbitrary creation overrides and
  a second launcher remain excluded; local `spacesuit launch` stays available.
- Remote restart of a default-deny environment. It remains available through
  local `spacesuit launch` in v1 and is deferred to `WP-023`.
- Replacing or customizing Codex CLI, Desktop, or Remote.
- Agent orchestration. WP-022 supplies communication only.
- Discord or Slack HTTPS ingress implementation in this package; the provider
  boundary must permit those later adapters without changing core identity.
- A Kubernetes Hub, Runtime Controller, pod-lifecycle provider, RBAC model,
  NetworkPolicy integration, operator, or CRD. That requires a separate
  owner-approved plan; existing external kubeconfig behavior is unchanged.
- Client-presence tracking, a connection broker, or a cross-client lock. Client
  attachment and disconnection are not Radio admission inputs.

## User journeys and scenarios

### Scenario 1: Control existing environments without runtime authority

```gherkin
Given Radio is enabled and several registered project environments are running
And remote lifecycle is disabled
When the owner uses natural Slack messages or exact controls to create fork resume steer interrupt or inspect Codex threads
Then the Hub routes every action to the exact environment and Codex thread
And lifecycle controls are unavailable
And the Hub cannot reach the runtime engine
And every agent environment retains only the engine authority admitted by its effective project configuration and network mode
```

### Scenario 2: Optional remote environment lifecycle

```gherkin
Given the owner locally enabled the Runtime Controller and locally registered an environment
When the owner requests observation retained stop or restart from Slack
Then the Controller accepts only the exact registered existing-environment operation
And restart succeeds remotely only for default-allow networking
And default-deny restart fails before mutation and requires local spacesuit launch
And provider credentials never enter the Controller
And new-container creation requires separately enabled registered Fresh authority while arbitrary runtime options and unscoped cleanup remain unavailable
```

### Scenario 3: Multiple projects environments and threads do not cross

```gherkin
Given one Hub serves two projects several Codex threads and two isolated environments for one project
When work and controls execute concurrently
Then every workspace Codex volume credential route notification Radio lease output and cleanup stays with its exact identity
And failure of one route environment Hub or Controller has only its declared blast radius
```

### Scenario 4: Exact retained recovery

```gherkin
Given an environment has a durable workspace durable Codex storage and a mapped provider attachment
When its container or app-server is replaced
Then the same EnvironmentId advances generation over the retained volumes
And the Hub reconciles and resumes the exact CodexThreadId
And an authoritative terminal result for the exact retained turn is delivered through the existing result path
And an authoritative still-active retained turn continues without recovery sending an interrupt
And advancing runtime observations alone does not turn either proven outcome into an uncertain failure
And an uncertain active turn is reported but never automatically replayed
```

### Scenario 5: Strong-network authority separation

```gherkin
Given strong network control is enabled
When a malicious agent attempts provider controller engine or cross-project access
Then provider controller cross-project and unconfigured engine access are denied
And the configured model endpoint explicit project routes and private Hub session path remain usable
And raw host-engine access is unavailable in strong mode
```

### Scenario 6: Provider-neutral Mission Control

```gherkin
Given Slack Socket Mode is the active provider transport
When the owner opens App Home or uses a project channel and agent thread
Then provider wire details remain inside the Slack adapter
And core routing uses stable internal identities and normalized actions
And a CLI Desktop Remote or Slack client may connect without first disconnecting another client
And upstream may retain both connections or cleanly displace the earlier connection
And a displaced client can reconnect read current authoritative thread state and continue without transcript replay
And the app-server provides the authoritative outcome for active turns pending requests stale controls and incompatible concurrent operations
```

### Scenario 7: Stop relaunch and full removal converge exactly

```gherkin
Given one locally launched Radio environment has an exact Hub route and optional Controller registration
When the owner stops that environment
Then the route becomes unavailable before compute stops
And host control waits until the Hub live worker has ceased work for that route
And runtime shutdown terminates active work without awaiting task completion approvals or provider delivery
And archived deleted or unavailable tasks cannot block teardown
And queued work and saved data remain retained without false task success or uncertain-command replay
And Stop pending describes the runtime operation and excludes conflicting lifecycle admission
And terminal failure leaves the route fenced and permits a fresh authorized owner attempt
When the owner successfully relaunches the same retained environment
Then local launch exact-registers and revalidates its current generations before Radio work resumes
When the owner instead confirms full removal of the environment
Then Spacesuit removes only its exact Hub records bounded artifacts Hub-owned SSH identity and Controller registration
And retries converge even when the route is absent but its Controller inventory remains
And unrelated routes installation registrations workloads and stores remain unchanged
```

### Scenario 8: Answer or review the exact pending request from Home

```gherkin
Given an exact task needs an answer or eligible inner approval
When the owner selects its request through Home and submits the existing native response control
Then the actual available request text is shown and the exact current authority is validated at opening and submission
And several pending requests require explicit selection
And official-client resolution or Radio interaction expiry invalidates that Home control without choosing another request
And Home never extends or reissues existing correlations while baseline authorized replay and recovery remain unchanged
And display content expires within 24 hours of its own initial in-memory admission without removing pending-request metadata
And absent transient content yields honest exact-task recovery without a new store or retention extension
```

### Scenario 9: Save an exact project notification preference

```gherkin
Given Radio is enabled and the registered owner opens an authorized project's detail
When the owner selects Off Needs attention or Attention and completion through its fixed native control
Then only that project's selected policy is durably saved before semantic success and its displayed saved value is refreshed
And a missing or unavailable environment task or Runtime Controller does not block the preference
And existing work delivery services and pending-request controls continue without restart
And Needs you shows authoritative attention even when notifications are Off
And stale controls cannot mutate after intervening policy changes or same-ID detach and re-registration
And Hub restart restores the saved policy and control revision
And duplicate unchanged conflicted or failed operations cannot partially mutate state or report a new saved value
```

## Requirements

The bounded notification-context increment uses current descriptive labels,
with the reason taken from the original presentation. Exact immutable route
and control authority remain independent of those labels. No event-time label
snapshot is required; unavailable or unrepresentable context remains explicit
in qualification and cannot pass the owner's full-context acceptance.

The front-matter requirements are mandatory. The new environment-session and
runtime-controller FRs own the two new security seams; existing Radio FRs are
amended in place for Hub placement, cardinality, thread controls, status,
catalogs, and notifications.

## Data and authority requirements

- Hub durable state contains only stable routes, ACLs, notification policy and
  its single bounded private control revision,
  deduplication, Radio leases, bounded delivery/outbox content, and the in-flight
  correlations required to recover commands, attachments, approvals,
  questions, and uncertain delivery. It is not a transcript store.
- Workspace and complete Codex storage remain authoritative and separately
  retained per environment.
- Provider credentials are installation-scoped Hub secrets supplied by
  protected files or platform secret mounts, never argv, ordinary environment
  variables, agent volumes, or project workspaces.
- Controller authority is installation/runtime-scoped and independently
  provisioned. A boolean cannot activate authority that was not granted.
- Slack IDs are attachment coordinates. They never become project,
  environment, agent, or Codex thread identity.
- Every cross-boundary request is bounded, authenticated, generation-fenced,
  idempotent where retryable, and fails closed on ambiguity or drift.
- Administration and durable Hub-state commits do not wait on provider,
  agent-session, app-server, or Controller network I/O. The isolated live-I/O
  worker must observe a route-unavailable revision and quiesce before stop or
  unregister can proceed; this coordination reuses the Hub and its existing
  state rather than introducing another process or data store.

## Dependencies and gates

The owner approved the opt-in native Fresh worker on 2026-09-06 if it is the
cleanest architecture. The source comparison in ADR-022 supports that choice.
The later same-day clarification removes prompts from creation entirely.
These amendments remain in this coherent WP-021 scope and do not activate
WP-022 or WP-023. Their full canonical validation is required before source
implementation; prior successful Settings validation does not prove this
new increment eligible or complete.

### Hard dependencies

- `WP-013`: independently owned environments.
- `WP-016`: operations, retention, recovery, and cleanup foundations.
- `WP-020`: proven Radio core, Slack adapter, app-server driver, and same-thread
  continuation behavior. Its native-host placement is superseded,
  not its protocol evidence.

### Entry gates

- Accepted `G1R`, `G5`, `G6`, and `G8`.
- Explicit owner activation recorded by this amendment.

### Owned surfaces

- Exclusively owned implementation, documentation, and evidence surfaces:
  `crates/spacesuit-cli/src/commands/extensions/operations/mod.rs`,
  `crates/spacesuit-cli/src/commands/extensions/operations/project.rs`,
  `RADIO_CONTROL_PLANE_ARCHITECTURE_AND_IMPLEMENTATION_PLAN.md`,
  `Cargo.toml`, `Cargo.lock`, `crates/spacesuit-radio/Cargo.toml`,
  `crates/spacesuit-agent-session/src/client.rs`,
  `crates/spacesuit-agent-session/tests/session.rs`,
  `crates/spacesuit-cli/src/commands/foundation/controller.rs`,
  `crates/spacesuit-cli/src/commands/foundation/launch.rs`,
  `crates/spacesuit-cli/src/commands/foundation/mod.rs`,
  `crates/spacesuit-cli/src/commands/foundation/native_client.rs`,
  `crates/spacesuit-cli/src/commands/fresh.rs`,
  `crates/spacesuit-cli/src/commands/mod.rs`,
  `crates/spacesuit-cli/src/commands/radio.rs`,
  `crates/spacesuit-cli/src/commands/remote.rs`,
  `crates/spacesuit-cli/src/commands/runtime.rs`,
  `crates/spacesuit-core/src/codex/mod.rs`,
  `crates/spacesuit-core/src/codex/remote.rs`,
  `crates/spacesuit-core/src/network_control/compile.rs`,
  `crates/spacesuit-core/src/projections/source.rs`,
  `crates/spacesuit-core/src/runtime_control/**`,
  `crates/spacesuit-provider-docker/src/bin/spacesuit-runtime-controller.rs`,
  `crates/spacesuit-provider-docker/src/lib.rs`,
  `crates/spacesuit-provider-docker/src/provider.rs`,
  `crates/spacesuit-provider-docker/src/radio_system.rs`,
  `crates/spacesuit-provider-docker/src/runtime_control.rs`,
  `crates/spacesuit-provider-docker/src/tunnel.rs`,
  `crates/spacesuit-radio/src/**`,
  `docs/assets/visual-brief.md`,
  `docs/concepts/codex-boundary.md`,
  `docs/concepts/how-it-works.md`,
  `docs/concepts/mission-control.md`,
  `docs/concepts/radio.md`,
  `docs/getting-started/first-project.md`,
  `docs/guides/radio-and-slack.md`,
  `docs/operations/recovery.md`,
  `docs/project/product-scope.md`,
  `docs/project/remote-pairing-plan.md`,
  `docs/reference/cli.md`,
  `docs/reference/platform-matrix.md`,
  `docs/reference/state-and-files.md`,
  `docs/security/authority-guarantees.md`, and
  `docs/security/model.md`.

`G9` remains the final cross-platform release gate and is not weakened. WP-021
contributes the corrected Radio topology to `G8R` and owns `G10`; neither gate
may be accepted until all of its declared live cells pass.

## Acceptance evidence

Fresh/Reuse acceptance must prove creation without any initial prompt or model
turn, one stable blank task destination, exact ready-only ordinary ingress and
no automatic future execution of premature messages. Verify Fresh from a
project with zero environments, independent clone/source/Codex state,
ordinary-user worker operation and existing strong-network admission. Reuse
must work without Controller authority and disclose shared files. Test exact
registration/revision/owner selection, quota reservation including Starting,
duplicate and conflicting creation, startup failure/retry/cancel, host/Hub/
Controller restart, exact import settlement, uncertainty and cleanup ownership.
Run the existing Windows/Linux workspace tests, strict Clippy, formatting,
trusted canonical validation and required image/package checks. Record actual
Slack Web and native iPhone creation/first-message journeys separately from
unit tests and the prototype. No unobserved native journey is passed.

The owner-approved Stop/Delete amendment must pass full canonical validation
before implementation. Prove current authority, durable route fencing and
actual live-worker I/O release before runtime shutdown. Active, approval-waiting,
archived, deleted and unavailable tasks and pending output cannot block teardown
or require task read/resume/interrupt. Verify retained data, uncertain-command
non-replay, conflicting admission, original-request recovery and unrelated-route
continuity. Test running/absent compute deletion and retained relaunch. Record
live Slack Stop/relaunch/Delete separately. Remove obsolete automatic-Stop code
and tests; add no service, store, schema, dependency, wire field or timer.

The bounded project-notification amendment must pass full canonical validation
before source implementation. Verify the three native selections, default and
saved display, exact registered-owner authority, empty/unavailable projects,
Controller independence, persistent policy/revision, stale and duplicate
rejection, A-to-B-to-A and same-ID re-registration, failed commits and revision
exhaustion. Prove no policy-only route-service restart or downstream call and
no loss of Needs you attention or pending work. Record Slack Web and native
iPhone preference usability separately. This increment does not provide new
proof for routine progress or authoritative-event notification delivery.

The direct Home Answer/Review increment must first pass full canonical
validation including its explicit content bounds. Acceptance then proves
actual normalized question/approval presentation, explicit request selection,
launcher/submission authority checks, no response on open/dismiss, upstream
first-response-wins, Radio interaction expiry, the separate 24-hour display
lifetime, bounded transient content and unchanged supported replay/recovery.
Slack Web and native iPhone observations remain separate evidence; tests or
Web inspection do not establish native iPhone usability.

The package must prove current qualification journeys 1 through 11 and 13 in the approved
architecture plan. In particular, tests must prove that the Hub has no engine
authority and each agent environment has only the engine authority admitted by
its effective project configuration and network mode, by inspecting actual
runtime configuration and by denied operations, not merely by code review.
Live Windows Docker and Slack cells plus uncoordinated CLI, Desktop, Remote, and
Radio connection to the same app-server and exact thread are direct evidence.
The journey must connect a new client while another is connected, accept either
upstream coexistence or clean displacement, then prove exact-thread continuation
after reconnect. It also covers ordinary turns, current status, steer,
interrupt, pending-request correlation, stale controls, and recovery without
replay. Focused lifecycle proof must additionally stall provider,
agent-session/app-server, and Controller I/O while local Hub administration
remains bounded; prove Socket Mode dispatch is push/event-driven and remains
available while Radio runs, performs zero history/environment/agent/Controller
work when no environment or admitted lifecycle job remains, and performs zero idle
downstream work while an unavailable retained environment has no admitted
lifecycle pending and waits for an event;
prove worker quiescence before compute stop, exact relaunch revalidation, and
idempotent generation-fenced full removal both with a current route and with
only retained Controller inventory.
Full macOS Docker
Desktop/OrbStack qualification remains deferred to the owner's physical
MacBook Pro. Journey 12 records the explicit Kubernetes control-plane
deferral and adds no WP-021 implementation or qualification cell. No separate
evidence framework or bulk corpus is permitted.

The ordinary formatted-reply increment is verified by TC-ACC-RADIO-001:
complete supported source, native formatting and authorized images/files in
normal Slack Web/iPhone conversations, mechanical multipart delivery including
attachments, actual escaped wire bounds, and safe part identities on retry and
upgrade. Delivery succeeds only after all body parts and files complete without
provider truncation.
Record the unresolved greater-than-65,536-character final-text limit separately;
a passing formatted reply does not close that limit or the overall owner goal.

### Acceptance commands

```text
cargo test --workspace --all-targets --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
./bin/spec-tools validate
```

External Windows and Slack journeys are recorded concisely in the
single WP-021 result.

## Open questions

- None.

## Spec delta

## ADDED

- The runtime-authority continuation tracks the first amended copies of existing
  `ARC-SYS-0001`, `FR-RADIO-007-LIFECYCLE`,
  `FR-HOST-CONTROL-009-RUNTIME-CONTROLLER`, and
  `IFC-HOST-CONTROL-RUNTIME-002` from the supporting archive. These are canonical
  document overrides at their original paths, not new product interfaces.

- The Controller connection correction tracks the directly amended existing
  `SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER` and `TC-CON-HOST-CONTROL-002`
  from the supporting archive. This preserves the connection-isolation
  contract and tests at their canonical paths without adding an interface.

- The automatic-launch continuation tracks directly amended existing
  `FR-RADIO-001-BINDING`, `FR-RADIO-002-SLACK-SOCKET`,
  `FR-CONFIGURATION-POLICY-007-RADIO`, `FR-HOST-CONTROL-008-RADIO`, `SPEC-HOST-CONTROL-001-OPERATIONS`,
  `SPEC-CONFIGURATION-POLICY-001-PLAN`, `IFC-HOST-CONTROL-OPERATIONS-001`,
  `IFC-CONFIGURATION-POLICY-PLAN-001` and its configuration schema,
  `TM-RADIO-001`, and `TC-ACC-RADIO-003` from the supporting archive.
  This preserves bounded canonical amendments at their original paths.

- The provider v4 continuation adds the first tracked copies of existing
  `SPEC-RADIO-001-CORE`, `SPEC-RADIO-002-SLACK`,
  `SPEC-RADIO-003-MISSION-CONTROL`, `TC-CON-RADIO-001`, and
  `TC-SEC-RADIO-004`, with their directly affected amendments. These canonical
  artifacts were already present in the initial context archive; tracking
  them preserves subsequent edits and adds no new product seam or gate.
- The owner-directed 2026-09-10 portable handoff publishes the existing
  `IFC-RADIO-PROVIDER-001` v4 contract as a first tracked copy, with its schema,
  this package, and supporting local context. This is document distribution,
  not a newly designed interface or implementation acceptance.
- `ADR-022`, `ADR-023`, `FR-ENVIRONMENT-005-RADIO-SESSION`,
  `FR-HOST-CONTROL-009-RUNTIME-CONTROLLER`,
  `IFC-ENVIRONMENT-RADIO-SESSION-001`, and
  `IFC-HOST-CONTROL-RUNTIME-002`.

## MODIFIED

- FR-RADIO-002-SLACK-SOCKET, SPEC-RADIO-002-SLACK and TC-INT-RADIO-001
  bound reconnect reads and preserve Slack reply throttling across restart.

- UC-RADIO-001 follows the active turn and shares the native Codex pending list.

- Long-lived delivery updates FR-RADIO-006-DELIVERY, FR-RADIO-008-MISSION-CONTROL,
  SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK, SPEC-RADIO-003-MISSION-CONTROL
  and TC-ACC-RADIO-003. Preserve compact individually indexed completed-input
  receipts to distinguish exact retries and changed content after provider
  retention. Index only routing and operation identities, digest and disposition.
  Keep message bodies in the existing expiring spool.

- Issue 180: `FR-CONFIGURATION-POLICY-001-CONFIG`,
  `SPEC-CONFIGURATION-POLICY-001-PLAN`, `TC-CON-CONFIGURATION-POLICY-001`,
  `FR-RADIO-004-AGENT-DRIVER`, `FR-RADIO-011-NOTIFICATIONS`,
  `SPEC-CODEX-002-CONTROL`, `SPEC-RADIO-002-SLACK`,
  `IFC-RADIO-AGENT-DRIVER-001`, `IFC-RADIO-PROVIDER-001` and their schemas,
  plus the shared-bundle review in `IFC-CODEX-SESSION-001`,
  `TC-CON-RADIO-001`, `TC-ACC-RADIO-001` and `TC-ACC-RADIO-003`: enable and
  qualify real Default-mode questions, preserve complete choice semantics and
  configured permissions, and require explicit answer/continuation evidence.

- `TC-ACC-RADIO-001` and `SPEC-RADIO-001-CORE`: create new Radio tasks with
  the equivalent native permission profile and verify saved full-access and
  read-only profiles after app-server restart without resume overrides.

- `TC-ACC-RADIO-003`: textual lifecycle guidance reuses its logical notice
  identity across message/app-mention delivery and retry, without admitting work.

- `TC-ACC-WORKSPACE-001`: exercise non-default shallow-branch acquisition,
  exact HEAD and normal upstream tracking for the Fresh source-selection fix.

- `FR-RADIO-004-AGENT-DRIVER`, `SPEC-RADIO-001-CORE` and `TC-INT-RADIO-001`:
  isolate valid correlated thread recovery rejections while preserving retained
  work, visible task unavailability and existing environment-session protections.

- `FR-ENVIRONMENT-005-RADIO-SESSION`, `IFC-ENVIRONMENT-RADIO-SESSION-001`,
  `SPEC-ENVIRONMENT-005-RADIO-SESSION`, `SPEC-RADIO-001-CORE`,
  `TC-CON-ENVIRONMENT-002`, `TC-SEC-RADIO-003` and `ADR-022`: verified session
  v2 attachment restaging, coordinated migration and visible recovery failure.

- FR-RADIO-007-LIFECYCLE: authorize demand discovery from retained routes and jobs.

- ADR-022, ARC-SYS-0001, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER,
  IFC-HOST-CONTROL-RUNTIME-002: one Controller-owned runtime inventory,
  independent client discovery, private reconciliation and retained-state migration.

- `SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER` and `TC-CON-HOST-CONTROL-002`: replace duplicate runtime registration with Controller-owned reconciliation, independent client discovery and exact retained-job recovery.

- `SPEC-RADIO-001-CORE`, `SPEC-RADIO-002-SLACK`, `TC-CON-RADIO-001`,
  `TC-SEC-RADIO-004` and the directly added canonical artifacts define the
  configured-owner automatic launch continuation, exact private-channel grants,
  durable setup reconciliation and retained SSH credential repair.

- `IFC-RADIO-PROVIDER-001`: correct the unreleased v4 work/view action,
  presentation, signed-provenance and retained-state transition contract in
  the owner-authorized PR 86 implementation continuation.

- FR-RADIO-007-LIFECYCLE, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER,
  SPEC-RADIO-001-CORE, SPEC-RADIO-003-MISSION-CONTROL,
  SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, IFC-HOST-CONTROL-RUNTIME-002,
  TC-ACC-RADIO-003, TC-SEC-RADIO-004 and this package: remove per-task Stop/Delete
  completion barriers, preserving exact authority, actual worker I/O release,
  retained data and uncertain-command non-replay (verifies: TC-ACC-RADIO-003,
  TC-SEC-RADIO-004). No wire or stored-format change.
- `FR-RADIO-011-NOTIFICATIONS`, `SPEC-RADIO-003-MISSION-CONTROL`,
  `TC-ACC-RADIO-003`, `TC-SEC-RADIO-004` and this package's spec/plan/tasks:
  expose the existing project notification policies through owner-authorized
  native controls with one durable control revision and atomic save, without
  an environment dependency, service restart or public interface change
  (verifies: `TC-ACC-RADIO-003`, `TC-SEC-RADIO-004`).
- WP-021 now owns the corrected Radio control-plane topology and is
  owner-activated before G9.
- `ADR-016`'s cross-client arbitration conclusion is superseded only by
  `ADR-023`; `ADR-020`, Radio lifecycle, Mission Control,
  concurrent-agent, threat, interface, gate, and module contracts.
- Radio/host-control lifecycle now distinguishes retained stop from full
  environment removal and requires an isolated Hub administration path,
  push-driven idle behavior, exact route quiescence/revalidation, and exact
  environment-owned cleanup without a new service or store.
- WP-020 evidence remains a dependency while its native-host topology is
  superseded.

## REMOVED

- Native `spacesuit` Radio residency and OS login autostart.
- Single-binding/cardinality as a product invariant.
- None.

## Owner-approved selected-environment Delete amendment (2026-09-08)

The owner approved remote management including deletion, and explicitly chose
selected-environment scope. This resolves the prior local-only deletion
conflict in HLR-PLATFORM-008, FR-HOST-CONTROL-009, SPEC-HOST-CONTROL-009,
IFC-HOST-CONTROL-RUNTIME-002 and this bundle in favor of separately confirmed
v3 Delete through existing full native removal. It does not authorize
whole-project deletion. WP-021's accepted dependencies and entry gates remain
the implementation front door; full canonical validation of this amendment
precedes implementation. G8R/G10 and deferred native qualification remain open.

```gherkin
Given one project has multiple independently owned environments and the selected one supports Delete
When the owner separately confirms permanent deletion of that environment
Then the Hub proves exact authoritative quiescence before common native removal
And Deleted requires that environment's owned runtime workspace Codex history and native Controller and Hub registrations to be absent
And the project registration other environments and their data remain unchanged
And duplicated delivery or process failure reconciles only the original frozen deletion
And partial or unverifiable cleanup is visibly failed or uncertain
```

### Automatic launch acceptance (2026-09-10)

Given the current project enables Radio and supplies the Slack credentials,
required permissions and owner identity, `spacesuit launch` SHALL make that
project available in its private Slack channel without any additional user
interaction. It SHALL discover the current project, ensure the Hub, synchronize
credentials, derive the provider identity, reuse or create its owned channel,
invite its owner, reconcile registrations and prepare/repair SSH automatically.
Repeated or interrupted launch SHALL converge on one channel and preserve all
retained work. A readiness claim requires the actual provider/project/session
route; tests SHALL include stale aliases, key loss, concurrent setup, ambiguous
create/invite replies, archived/missing channels, authorization drift, reboot of
the Hub during setup and unchanged other-project work. Live/native qualification
remains separately recorded and is not implied by automated tests.

### Hardened-image runtime qualification correction (2026-09-18)

The owner-authorized release replay exposed a mismatch between the approved
Chainguard Hub image and native Hub verification: Wolfi inherits
`SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt`, while verification accepts
only PATH. Accept that one image-owned CA path, at most once, alongside exactly
one PATH entry. Preserve acceptance of the previously qualified image without
the optional variable. Reject every other variable, duplicate, missing PATH,
or substituted CA path. Retain all existing identity, mount, network, capability,
credential and health requirements. This corrects image compatibility without
changing authority, public interfaces, storage, or release gates.

Replay replacement of the installation Hub and restoration of its exact
recorded project connections against the local hardened image. A healthy Hub
alone is insufficient evidence. Keep unrelated environments and their durable
state intact, and report any remaining native SSH or client failures explicitly.
