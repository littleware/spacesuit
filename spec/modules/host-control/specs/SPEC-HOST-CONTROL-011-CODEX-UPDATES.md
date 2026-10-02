---
id: SPEC-HOST-CONTROL-011-CODEX-UPDATES
aliases: []
type: spec
title: Bounded background Codex preparation and activation
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-10-02'
updated: '2026-10-02'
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
The selected `between-turns` mode requires a source-qualified mechanism that
fences and drains all required work, including direct commands. If unavailable,
report deferred and retain the serving process; do not issue a speculative
signal or silently switch modes. Codex 0.160.0's SIGHUP fails this condition as
recorded in WP-025. `on-start` consumes only a cached candidate while the owning
lifecycle already holds admission and proves the old process absent. Package
installation does not download on that path. Restore the existing app-server,
SSH and Hub/session routes with a new process generation and the same durable
thread. Uncertain effects remain unresolved until exact inspection; no blind
retry, timeout escalation or unverified rollback.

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
journeys, including the expected nonmutating deferral for an unsupported drain.

## Observability

Use bounded update status and existing operation IDs. No conversation, credential
or private path enters a receipt or log. Emit no repeated unchanged status.

- Logs: existing `operation_id` and status `phase` identify an outcome.
- Metrics: tests assert `retained_package_count` and `in_flight_build_count`
  against existing state; no new metrics service is introduced.
