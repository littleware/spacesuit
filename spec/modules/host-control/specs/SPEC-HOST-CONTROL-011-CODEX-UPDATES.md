---
id: SPEC-HOST-CONTROL-011-CODEX-UPDATES
aliases: []
type: spec
title: Bounded background Codex preparation and activation
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-10-02'
updated: '2026-10-14'
implements: [FR-HOST-CONTROL-011-CODEX-UPDATES, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-002]
depends_on: [IFC-HOST-CONTROL-RUNTIME-002, IFC-CODEX-SESSION-001, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CONFIGURATION-POLICY-PLAN-001]
related_adrs: [ADR-026]
---

# Preparation and activation

The Controller owner polls one bounded preparation worker every tick, including
ticks with administrative traffic. Persist schedule and selected candidate in
the existing private Controller store before dispatch; restart cannot cause a
tight release-check loop. The worker receives immutable preparation inputs,
does not invoke lifecycle methods, and returns a result for the owner to
revalidate against current registration. Fake time, release metadata, package
bytes and provider adapters supply deterministic tests.

Use the fixed official stable endpoint and existing downloader. Reject drafts,
prereleases, duplicate/wrong architecture assets, nonofficial URLs, missing or
mismatched SHA-256 and archives over 256 MiB. Stage one complete verified
package atomically, sharing it across same-architecture environments. Keep at
most two complete packages and one incomplete preparation per architecture;
capacity exhaustion defers instead of deleting a required package. Persist
only bounded metadata and package bytes, without credentials or transcripts.

Automatic checks use the latest saved project policy. Explicit false prevents
both new automatic work and activation of a result already in flight. Cadence
is measured from the last attempted check; a new cadence is evaluated on the
next tick. Manual update requests immediate preparation and shares any in-flight
check. Failures are reported through existing private administration and update
status without recurring log noise. Strong-network activation continues to
require its existing native admission; this package does not activate WP-023.

Activation uses the existing lifecycle journal and updater's exclusive lock.
Recheck ownership, policy, exact candidate and current package before mutation.
The selected `between-turns` mode uses the owner-approved best-effort idle
boundary. Observe the whole managed app-server's loaded threads, active work,
pending interactions and known background commands through official surfaces;
supported hook activity may supplement those observations. Require the configured
`update_idle_seconds` (default 60) of continuously observed idle state. Measure
the interval with monotonic time and reset it after activity, changed thread or
process identity, lost observation, Controller restart or policy change. Unknown
activity is not idle. Recheck just before sending non-escalating SIGHUP to the
exact owned process. The existing upstream turn drain handles a racing turn;
independent commands can still race and fail. Record and test this accepted
limitation rather than claiming an atomic all-client admission boundary.

Prepare the candidate inside the retained environment asynchronously before
requesting shutdown: verify bytes, extract into a bounded root-owned inactive
package directory, check metadata and executables, and record the exact digest.
Never change the active link during preparation. Hold the existing package lock
for preparation/publication and preserve the active package. After graceful
process exit, publication verifies the staged identity and switches the link
without network I/O or archive extraction. A shutdown that has not completed
remains pending without TERM/KILL escalation; continue servicing Controller
administration and recovery while waiting.

`on-start` consumes only a cached candidate while the owning
lifecycle already holds admission and proves the old process absent. Package
installation does not download on that path. Restore the existing app-server,
SSH and Hub/session routes with a new process generation and the same durable
thread. Uncertain effects remain unresolved until exact inspection; no blind
retry, timeout escalation or unverified rollback. Emit one concise update notice
per activation through an existing supported user-visible client surface after
readiness is restored, and make it available on reconnect. Include prior/current
versions without user content. Notice delivery cannot trigger model inference,
replay work, or convert a failed startup into an applied result. Qualify the exact
upstream presentation behavior before selecting the notification mechanism.

Qualify interactive continuation on the exact retained thread after readiness
and a fresh headless task through the public command. Automatic updates need
not preserve headless resume compatibility, as defined in FR-CODEX-004-HEADLESS;
retain the official arguments and ordinary failure reporting without replay.

## Optional image preparation

The independent Rust builder uses the fixed input/output contract in the Docker
provider IFC. Its separate container is explicitly enabled with an immutable
builder image at installation level; absent configuration disables image jobs.
The Controller invokes at most one job asynchronously, with the existing engine
socket and package input only. No Controller volume, workspace, Codex home,
authentication, Remote enrollment or lifecycle socket is mounted. The builder
is another trusted engine client, not a security isolation boundary.

The fixed recipe adds the verified official package and required notices over
the exact immutable parent, preserving project dependencies and image config.
It never executes a project Dockerfile or accepts arbitrary recipe text. Reuse
requires identical parent/package/architecture/recipe; inspect the produced
image's contract and runtime before publishing its immutable ID. Use a derived
updater-owned namespace, never the parent's tag. Record the concise provenance
in the result and image labels. New creation uses a verified matching variant;
existing containers retain their image and update through the independent
runtime path. A changed original parent invalidates selection.

## Failure modes

Retain variants needed by registered baselines or owned containers. Delete only
exactly labeled unused artifacts with ordinary in-use protection; never global
prune or force removal. A bounded failed build can cancel its own job but cannot
stop an environment. Test the builder independently with a synthetic project
sentinel and no Controller, Hub, Codex account or runtime state.

## Test hooks

Adjacent tests inject time, official metadata, package bytes and Docker outcomes.
TC-ACC-HOST-CONTROL-003 owns the real continuation and independent builder
journeys, including idle reset, preparation during activity, racing interruption,
continuation, notice presentation and non-escalating shutdown recovery.

## Observability

Use bounded update status and existing operation IDs. No conversation, credential
or private path enters a receipt or log. Emit no repeated unchanged status.

- Logs: existing `operation_id` and status `phase` identify an outcome.
- Metrics: tests assert `retained_package_count` and `in_flight_build_count`
  against existing state; no new metrics service is introduced.
