---
id: FR-RADIO-009-CONCURRENT-AGENTS
aliases: []
type: fr
title: Run multiple threads and isolated environments without crossing state
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-24'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-008]
depends_on: [FR-RADIO-001-BINDING, FR-RADIO-003-AUTHORITY, FR-RADIO-004-AGENT-DRIVER]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# FR-RADIO-009-CONCURRENT-AGENTS: Run multiple threads and isolated environments without crossing state

## Requirement statement

Spacesuit SHALL distinguish a new Codex thread in an existing environment from
a new isolated environment. A project channel SHALL identify one registered
project and each provider root conversation SHALL attach to one exact Codex
thread. New, fork, and resume SHALL operate inside a selected already-running
environment without Runtime Controller authority.

Threads in one environment share its mutable workspace and `CODEX_HOME`; the UI
SHALL disclose that they are not isolated concurrent writers. Genuine parallel
agents SHALL use separately identified environments with separate workspaces,
Codex volumes, credentials, networks, generations, and Radio writer leases.
The Fresh action SHALL create an independent environment from the selected
registered project/template and configured or typed override source through
IFC-HOST-CONTROL-RUNTIME-002. The Controller owns default-allow launch without a
native client; strong mode retains required native admission. Fresh SHALL never
fall back to a shared environment.

Fresh SHALL offer an optional session name. Omission selects `default`; an
explicit name uses the existing project-local session identifier rules. The
Controller SHALL resolve the default, check whether that session exists or is
reserved, and use the same launch path as native requests. An occupied session
SHALL produce a clear "Session already exists" result in the existing project
channel. Slack SHALL only submit the input and display the result; it SHALL not
allocate an alternative name, reuse compute or create another channel. Exact
delivery replay SHALL retain the original operation and result.

Cross-agent orchestration remains outside this requirement.

Fresh and Reuse provider roots SHALL visibly identify the configured project
name and selected session, including literal `default`, during startup, Ready,
unavailability and failure. These labels SHALL use validated selection or
registration metadata, never inferred opaque identities. They SHALL remain
independent of Codex task titles and SHALL grant no routing authority.

Creation SHALL take no prompt. Fresh prepares the environment and its blank
provider conversation; Reuse prepares a blank conversation for the exact ready
selected environment and states "Shares files with existing tasks". Becoming
Ready SHALL start no model turn. The owner then submits ordinary messages to
that conversation through existing ingress. Before the first message, the
Hub's existing attachment reservation identifies the blank destination; it
SHALL NOT invent a Codex thread ID or history. The ordinary first-message path
creates the authoritative Codex thread and attaches its returned identity.

Fresh SHALL use an independent managed clone of the specified source and
separate Codex history. It SHALL display the project's configured source by
default and allow the existing typed ref override, including branch and PR
number, within that same repository. Ordinary Git/GitHub workflows inside the
workspace manage later branches and PRs. Starting,
failure and lost replies SHALL preserve the admitted environment identity.
Ordinary launch after correction inspects that selected environment before effects;
ordinary confirmed removal discards unwanted partial state. Ready requires
workspace preparation, required admission, healthy exact session/app-server and
committed Hub registration. Cancelling a view is not runtime cleanup authority.

Messages arriving before readiness SHALL receive not-ready guidance and SHALL
NOT be retained for automatic execution after startup.

For Codex Desktop, every independently addressable environment SHALL
retain one distinct authenticated host-loopback SSH endpoint. Threads in that
environment share the endpoint; Spacesuit SHALL NOT allocate a port per thread
or add an SSH routing gateway in WP-021.

Those endpoints do not provide cross-client exclusion. Spacesuit SHALL admit a
new client read or resume against the exact thread without requiring another
client to disconnect, without a client-ownership lock, and without treating an
active turn or pending request as a connection conflict. The authoritative
app-server MAY keep clients subscribed together or cleanly replace an existing
connection. Every remaining or later reconnected client SHALL continue the
same exact thread. The app-server remains authoritative for one active turn and
first-response resolution of pending requests; Radio-local and app-server
fences remain independent.

Retained stop SHALL first mark the exact environment route unavailable and
wait until Hub workers for that route are quiescent before runtime mutation.
While unavailable, no new thread, agent-session/app-server operation, or
Controller probe may target it. A successful local relaunch SHALL exact-
register and revalidate the current route and generations before making it
ready again. Full local environment removal SHALL instead delete the exact
environment-owned Hub routes, thread/attachment/outbox/lifecycle records,
bounded route artifacts, Hub-owned SSH identity, and optional Runtime
Controller registration. Removal SHALL be idempotent and generation-fenced,
including when the route is absent but a matching retained lifecycle profile
remains; unrelated project and installation records remain intact.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Start another thread in a running environment

```gherkin
Given a registered project has one running environment
When the owner starts a new thread or forks or resumes an existing thread
Then Spacesuit uses that environment's exact app-server without a Runtime Controller call
And creates or attaches the exact provider conversation to the returned Codex thread
And discloses that its workspace is shared with other threads in that environment
```

### AC-2: Select a locally launched isolated environment

```gherkin
Given the owner locally launched and registered two independently identified environments for one project
When the owner selects the second environment and starts a Codex thread from Mission Control
Then the Hub uses only that environment's exact authenticated session and app-server
And no identity state credential output or Radio writer lease crosses another environment
And selecting those existing environments performs no remote creation
```

### AC-3: Missing capability or unsafe target

```gherkin
Given a selected target is stale shared plan-divergent foreign or already exclusively owned or a lifecycle action lacks current Controller capability
When the owner requests a thread control or retained lifecycle action
Then Spacesuit rejects it before app-server or runtime mutation
And never silently shares a writable target or broadens runtime authority
```

### AC-3a: Create first, then send prompts

```gherkin
Given one project has a saved default-allow launch definition and no running environment
When the owner opens New task and accepts the default Fresh choice without a prompt
Then one operation reserves capacity and prepares one independent environment through the shared Controller lifecycle
And the same blank conversation shows Starting then Ready only after exact session and registration proof
And creation and readiness issue no model turn
When the owner sends the first ordinary message after Ready
Then existing durable ingress starts and attaches the exact Codex thread once
When the owner creates another task by explicit Reuse
Then a blank conversation in the selected ready environment discloses shared files and waits for its first message
And Reuse needs no Runtime Controller operation
```

### AC-3b: Startup recovery and ordinary launch

```gherkin
Given a Fresh operation has reserved its exact environment and source selection
When delivery repeats or the Hub or Controller restarts
Then its original operation and owned resources are reconciled before further creation
And changed selections under the same operation conflict
When the owner corrects the failure and launches the selected environment again
Then its owned partial state is inspected before further effects and no model turn is started
And unknown partial resources remain visibly uncertain until exact reconciliation
And no retained files are purged and no shared-environment fallback occurs
```

### AC-4: Direct phone Remote pairing and retained access

```gherkin
Given an owner-authenticated Spacesuit app-server supports upstream Remote Control
When the owner requests pairing at launch or later through its authorized Slack attachment
Then the existing app-server enrolls directly with ChatGPT and returns a short-lived pairing code
And only the requesting owner receives the code outside the agent conversation and durable Hub output
And a paired phone can later select and continue the exact environment's Codex threads without Desktop running
And a restart retaining Codex authentication and enrollment restores Remote access without a fresh pairing code
And expired unconsumed codes can be replaced by a new request without restarting the environment
And unauthorized or replayed Slack messages never create pairing codes
And strong networking admits the required explicit relay and authentication origins while preserving other denials
```

```gherkin
Given CLI or the authorized Slack task owner requests Remote setup for one existing environment
When its ChatGPT sign-in is missing or Remote requires renewed sign-in or MFA
Then the same app-server starts its documented device-code login
And only the requesting owner receives the verified OpenAI URL and temporary user code
And the owner completes sign-in and MFA on OpenAI's page
And a matching successful login completion resumes pairing once on the same app-server
And a failed or expired login preserves workspace threads and configured auth-sharing mode
And rejected enrollment after that login stops visibly without another login loop
```

```gherkin
Given the environment already has a paired Remote device
When the owner requests setup without selecting another device
Then the existing connection is enabled and reused without creating another code
When the owner explicitly requests another device
Then a fresh temporary pairing code is created for that same environment
And reused tasks are separate threads under its existing Codex workspace project
And fresh environments retain separate projects and Remote connections
```

### AC-5: Client-neutral continuity within one environment

```gherkin
Given one official client is using an exact Codex thread
When Radio or another official client reads or resumes that thread without a prior disconnect
Then Spacesuit admits the request without a client-ownership or quiescence precondition
And the app-server may keep both clients subscribed or cleanly replace an existing connection
And every remaining or later reconnected client reads or resumes that same exact thread
And the app-server admits only one active turn and only the first valid response to each pending request
And every Radio writer fence remains local to the exact environment and installation route
And Spacesuit does not record or use client presence as an admission condition
```

### AC-6: Exact retained stop relaunch and removal

```gherkin
Given two registered environments are ready and one has an optional Controller profile
When the owner retained-stops the first environment
Then its exact Hub route becomes unavailable and its workers quiesce before compute stops
And no work or lifecycle probe targets it while the second environment remains usable
When local launch successfully relaunches the retained environment
Then its exact current route and generations are registered and revalidated before work resumes
When full local removal is instead retried after either a present route or a route-absent retained profile
Then only that environment's Hub records artifacts SSH identity and Controller registration are absent
And every exact retry converges without crossing the second environment or installation records
```

## Data requirements

- Inputs: registered project, selected environment and generation, workspace
  identity, accepted plan, app-server identity, SSH allocation, owner identity,
  provider project channel, and optional Controller capability/environment
  registration.
- Outputs: versioned project/environment/thread/attachment records, explicit
  ready/unavailable state, fenced Radio writer ownership, worker-quiescence
  receipt, and exact cleanup identity/receipts.
- Validation rules: display names never identify targets; project,
  environment, workspace, app-server, Codex thread and provider attachment
  identify the intended destination. Authentication and effective permissions
  authorize commands. Cached runtime generations and plan/driver observations
  do not impose another connected-client gate.

## Error handling

- Registration, destination, port, Radio journal lease, provider and actual
  capability conflicts fail before model input or mutation. Lifecycle commands
  resolve current owned Controller facts automatically; a cached revision does
  not require owner repair. In-flight effects retain their own journal and
  ownership checks. A matching already-absent record is an idempotent outcome.
- Failure of one project, environment, or thread never stops, rebinds, or
  changes another unless the owner invokes a separately authorized aggregate
  action.

## Edge cases to test

1. Two simultaneous thread starts and duplicate provider delivery.
2. Several threads share one environment while an isolated environment runs in parallel.
3. Port reuse after verified environment teardown and stale Desktop entries.
4. Project deletion while environments are active and channel archival/recreation.
5. Controller capability disappears between UI render and action dispatch.
6. A new client connects while another remains attached; upstream keeps both
   subscribed or cleanly displaces one, which later reconnects to the exact
   thread.
7. Two subscribed clients target one active turn or answer one pending request;
   exact turn identity applies and the first accepted request response wins.
8. Stop races queued/active route work; relaunch races worker quiescence; full
   removal is interrupted at each Hub/Controller/SSH/artifact/local-record
   boundary, including an absent route with a retained profile.

## Observability evidence

- Redacted ownership graph, generation and Radio lease fences, client-admission
  and continuity observations, first-response dispositions, SSH allocations,
  thread/attachment identities, capability decisions, and scoped cleanup receipts.

## Open questions

- None.
