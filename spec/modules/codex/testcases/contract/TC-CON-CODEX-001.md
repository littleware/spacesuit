---
id: TC-CON-CODEX-001
aliases: []
type: testcase
title: Freeze and verify IFC-CODEX-SESSION-001
status: draft
module: codex
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
level: contract
verifies: [FR-CODEX-001-PAIR, FR-CODEX-002-REMOTE, FR-CODEX-003-INTERACTIVE, FR-CODEX-004-HEADLESS, FR-CODEX-005-TRANSPORT, IFC-CODEX-SESSION-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-CODEX-001-SESSION]
use_case_refs: []
automated_by:
  - crates/spacesuit-admission-supervisor/src/package.rs::tests::codex_packages_preserve_arbitrary_content_links_and_executable_bits
  - crates/spacesuit-admission-supervisor/src/package.rs::tests::codex_archive_safety_is_independent_of_filenames
  - crates/spacesuit-admission-supervisor/src/package.rs::tests::codex_installation_rejects_corruption_and_writes_through_links
  - crates/spacesuit-admission-supervisor/src/package.rs::tests::codex_inspection_rejects_mutable_content_external_links_and_wrong_owner
---

# TC-CON-CODEX-001: Freeze and verify IFC-CODEX-SESSION-001

## Contract under test

- Contract ID: IFC-CODEX-SESSION-001; its declared definition subset in the
  shared Codex provider-root `schema.json` bundle. The Radio driver subset is
  independently verified by `TC-CON-RADIO-001`.

## Preconditions

- The Codex provider schema bundle at major version 7 and every declared consumer
  revision are fixed; this test semantically owns only the
  `IFC-CODEX-SESSION-001` definitions, while the Radio suite owns its declared
  subset.
- Positive, boundary, unknown-field, unknown-version, invalid-enum, missing-field, and stable-error fixtures exist.
- Canonical serialization and compatibility rules are available to all consumers in both supported host builds.

## Steps

Verify immutable baseline identity and the active verified package identity
independently. TC-ACC-HOST-CONTROL-003 owns managed-update acceptance, including
the configured observed-idle interval, accepted independent-client race,
continuation and user-visible notice. Connecting clients never select the
candidate release.

1. Validate the provider-root schema against Draft 2020-12 and resolve every internal reference.
2. Round-trip canonical positive and boundary fixtures through every provider and consumer implementation.
3. Feed malformed, unsupported-version, unknown-field, contradictory, and
   stable-error fixtures to each reader and compare outcomes. Include
   valid image-owned release/digest metadata and missing, contradictory, or
   project-restated version identities. For compatibility records, accept
   equal or different native/environment releases for macOS arm64/amd64 and
   Windows 10 amd64 native cells with a Linux environment runtime sharing the
   key architecture. Reject Linux native, Windows
   arm64, non-Linux environment runtime, artifact-level release/platform/architecture
   restatements, release equality used as an allowlist, detached evidence pair
   IDs, duplicate corpus identity,
   incompatible launch evidence, and compatible evidence without acceptance
   time. Include zero or missing headless output limits, each backpressure
   reason, bounded accounting, and every observed process result. Exercise
   foreground Docker exec and headless cancellation, deadline, output limit
   and client signal. With the command still active require transport cleanup,
   unknown completion, no terminal event and no replay. Race cancellation
   against a known numeric exit and preserve the result and streams. Validate the
   discriminated app-server transports: the Radio environment-session variant
   requires exact project, environment, environment generation, agent-session,
   connection generation, stable app-server, process generation,
   authentication handle, private scope, and installation-Hub client identity;
   WebSocket requires an authentication handle, backend raw tunnel, and host-
   loopback scope. Desktop SSH requires key authentication, environment-terminated
   upstream sshd, the official app-server proxy, managed default Unix socket,
   and source-qualified bootstrap suppression. Require a positive process
   generation in all variants. Validate
   exact thread, installation-Hub client, environment/session generations,
   single-app-server, and positive Radio-fence fields on Radio-bound records.
   Require positive uncoordinated-client-attachment capability with no
   client-presence admission input. Validate that a
   new client is not blocked by Spacesuit while another is connected, upstream
   may coexist or cleanly displace that client, a displaced client reconnects
   to the exact thread on the same app-server process, and app-server
   turn/request/target state rather than client presence arbitrates controls.
4. Run old-reader/new-writer and new-reader/old-writer fixtures for every supported compatibility pair.
5. Regenerate typed bindings and compare schema fingerprints, committed fixtures, redaction behavior, and generated-contract drift.
6. For native connection, distinguish absent, unusable, nonzero, timed-out,
   excessive-output, malformed, and valid installed-client version probes.
   Preserve the invoking user's native bootstrap environment. With a host-only
   MCP entry enabled, start and reconnect the official native TUI through the
   product transport to interactive readiness. Confirm that an invocation-only
   native expectation override preserves environment MCP startup and connected
   tools. Exercise server names containing punctuation as literal names,
   explicit user arguments, invalid inspection output, and credential sentinels
   in ignored inspection fields; no raw inspection data may reach errors or logs.
7. Inspect image-installed and newer managed official Codex packages using only
   their active runtime facts. Accept consistent updated packages independently
   of the image's original release, reject contradictory reported versions,
   and reconnect to a retained container with a large developed workspace.
   Unrelated filesystem changes must not affect inspection or trigger workspace
   enumeration; retain the same container and workspace. Exercise actual runtime
   inspection with added, removed and renamed optional upstream helpers/resources.
   Those changes do not determine compatibility. Verify protected ownership and
   executable permissions, safe internal links, and rejection of links escaping
   the installation. No fixed auxiliary-helper list or observation count is an
   upstream compatibility requirement. Fabricated facts alone do not prove the
   installed package is usable.
8. Through the public managed native connection, exercise official new, explicit
   resume, interactive `/resume`, and fork with the qualified client/runtime.
   Verify saved task permissions remain authoritative, an active command
   completes once on the same app-server, and a subsequent prompt has a visible
   result. On new prepared and registered-only launches verify the selected
   project approvals, sandbox and nested permission profile in the client.
   Explicit options follow project defaults. Explicit resume and fork must
   omit project permission overrides. Keep host settings and outer containment
   unchanged. Confirm doctor accepts an observed attachment only while the
   client executable, release, compute, generation and runtime still match.
   Exercise a changed executable and stale environment binding independently.
9. Update an owned environment with the verified complete official package.
   Test arbitrary additional and renamed files, removed optional helpers, safe
   internal links, and new optional upstream metadata without changing Spacesuit
   code or a version list. Both image construction and managed updates accept
   these changes. Reject digest mismatch, traversal, escaping links, duplicate
   destinations, special devices and privilege-bearing permissions before
   publication. Confirm every upstream executable retains its executable semantics
   and all supplied resources/notices remain present. Run the selected latest
   official Codex through actual app-server initialization, a file-producing task,
   command execution and continuation after stop/start. Distinguish
   proven rejection from uncertain publication; a rejected automatic update
   reports deferral and retains the valid prior runtime. Reopen the journal
   and reconcile the matching interrupted-update intent under the shared
   exclusive package lock. Verify completed publication and safe retry from the
   unchanged quiescent package; conflicting contents fail visibly. A competing
   updater cannot publish outside that lock. Verify read-only
   inactive-package cleanup with all container capabilities dropped.
   Run Codex as the configured non-root user with capabilities dropped;
   root's inability to read its executable link must not allow an update.
   Observe quiescence without additional privileges and check it again before
   publication. Active and late-starting processes defer without changing the
   active package; exited zombies do not block, and a failed observation does
   not prove absence. A subsequent ordinary update after Codex stops must
   succeed and retain the workspace.
   Mismatched intents and unknown effects
   stay unresolved. Observe a Controller-restarted process before configuration
   stop, retain the same compute/workspace, and prove retry and normal cleanup.
   Include an official proxy connected through the managed socket's resolved
   alias. Crossed peers, changed aliases, wrong executable/UID and PID reuse
   must still fail ownership verification.

Verify the native Remote bootstrap against the exact qualified project schema:
repeated launch preserves one project's ID, name, and sole `/workspace` root;
complete paginated discovery precedes idempotent creation; unrelated projects
remain unchanged. Reject ambiguous or multiple workspace roots, duplicate IDs,
malformed responses, cyclic cursors, exhausted bounds, unsupported methods,
and invalid creation responses without false readiness. Verify existing tasks
are not moved and the same app-server process remains authoritative.

## Expected results

- All consumers accept exactly the same valid values and reject the same invalid or unsupported values with stable typed errors.
- Every valid pair has exactly one canonical key containing independent native
  and environment releases, supported native platform, Linux environment
  platform, and shared architecture. Artifact records cannot contradict that
  key. Compatibility evidence contains its exact observed tuple and one
  version-and-digest corpus key; launch cannot carry a
  second pair or corpus reference.
- Canonical public values round-trip without semantic loss and never serialize secret bytes or host-private paths.
- Version 7 compatibility values fail closed in version 6 readers. The
  Codex provider-root fingerprint changes independently of the Radio provider
  bundle fingerprint.
- Headless readers reject absent or non-positive limits, accept exactly the
  declared backpressure variants, and preserve opaque caller data-plane
  object, array, scalar, and null JSON payloads without copying them into
  observability fixtures.
- Additive and breaking changes follow the declared versioning policy; unsupported major versions fail rather than degrade.
- The provider-root fingerprint changes if and only if either declared Codex
  interface subset changes, and the affected semantic suite identifies which
  interface changed.

## Test data

- Schema bundle; canonical same-release and cross-release macOS arm64/amd64 and
  Windows 10 amd64 positive pairs; platform, architecture,
  release-restatement, release-equality-gate, detached-evidence,
   corpus, and launch-verdict negative fixtures; authenticated private
   environment-session, authenticated host-loopback WebSocket tunnel, and
   Desktop SSH/proxy fixtures; uncoordinated client-attachment,
   coexistence-or-displacement, exact-thread reconnect, and Radio-fence fixtures;
   installation-Hub and environment/session/stable-app-server/generation fixtures;
   compatibility-pair fixtures; generated bindings; and secret/path sentinels.

## Evidence / observability

- Schema validation log, direct positive/negative pair matrix, per-consumer
  conformance report, round-trip snapshots, compatibility matrix, fingerprint,
  and zero redaction leaks.
