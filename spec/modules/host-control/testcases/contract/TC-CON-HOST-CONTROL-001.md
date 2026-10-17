---
id: TC-CON-HOST-CONTROL-001
aliases: []
type: testcase
title: Freeze and verify IFC-HOST-CONTROL-OPERATIONS-001
status: draft
module: host-control
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
level: contract
verifies:
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-005-CONCURRENCY
- FR-HOST-CONTROL-006-OPERATIONS
- FR-HOST-CONTROL-008-RADIO
- IFC-HOST-CONTROL-OPERATIONS-001
- NFR-PLATFORM-OPS-002
spec_refs: [SPEC-HOST-CONTROL-001-OPERATIONS]
use_case_refs: []
automated_by: []
---

# TC-CON-HOST-CONTROL-001: Freeze and verify IFC-HOST-CONTROL-OPERATIONS-001

## Contract under test

- Contract ID: IFC-HOST-CONTROL-OPERATIONS-001; provider-root schema.json bundle.

## Preconditions

- The provider schema bundle for IFC-HOST-CONTROL-OPERATIONS-001 and every declared consumer revision are fixed.
- Positive, boundary, unknown-field, unknown-version, invalid-enum, missing-field, and stable-error fixtures exist.
- Canonical serialization and compatibility rules are available to all consumers in both supported host builds.

## Steps

1. Validate the provider-root schema against Draft 2020-12 and resolve every internal reference.
2. Round-trip canonical positive and boundary fixtures through every provider and consumer implementation.
3. Feed malformed, unsupported-version, unknown-kind, unknown-field,
   contradictory, and stable-error fixtures to each reader and compare
   outcomes. Cover every operation discriminator, its allowed field set and
   conditional requirements, global/project/environment scope fixtures,
   invalid operation/scope combinations and sentinel-ID attempts, required and
   forbidden plan-fingerprint cases, required and forbidden destructive-
   authorization cases for reset, recreate, recovery, and garbage collection
   plus replay across operation/scope/plan tuples, removal confirmation and
   `--yes` cases, every
   global/project/environment authentication-status case and the environment-
   only plan-bound authentication-refresh case, remote-default and every typed
   workspace-ref variant, remote/local-only conflict negatives, every
   operation-to-result-family mapping, each machine-payload discriminator,
   nested-versus-envelope operation-ID mismatches, typed error details, and
   typed enforcement proofs. Exercise every canonical durability pair and
   reject every cross-pair, an embedded destructive flag, and provider
   delegation of `controller-journal`. Verify destructive scope and authority
   only through their separate operation fields.
   Verify bare CLI removal lists the current project's environments and requires
   checkbox selection of one or more entries, then previews them before one
   confirmation. Cover initially unchecked entries, arrow navigation, Space
   toggling including unchecking, Enter submission, Escape/empty cancellation,
   paging, empty inventory, unfinished launches and a different project.
   Verify terminal restoration and plain styling under NO_COLOR; cursor controls
   stay on TTY stderr and JSON stdout remains one parseable result. An explicit
   `--session` bypasses the chooser; with `--yes` it requires no interaction.
   Refuse absent explicit sessions with project/session and selection guidance;
   preserve backend failures as such. Without TTY stdin/stderr require `--session`, including
   when `--yes` is present. Omitted components select the closed `compute`,
   `workspace`, `codex-session`, and `engine` set without shared services.
   Verify `--project` selects
   a registered project by name, `--session` selects one environment, and
   `--component` preserves every omitted component and rejects a provider-
   coupled selection that would also destroy an omitted component. Verify `remove hub` and
   `remove controller` select only their respective workload containers and
   retain named service volumes. Verify `remove all` accepts no selector,
   selects every environment, both workloads, and their now-unused shared
   system network, and requires exactly `remove all` interactively or `--yes`.
   All removal forms support dry-run and human
   or JSON output without a public destructive-authorization token. Reset and
   recreate still require explicit scopes and scope-bound authorization.
   For omission-based full environment removal, require exact generation-
   fenced idempotent receipts for its Controller registration/profile, Hub
   route/thread/attachment/outbox/lifecycle records and bounded artifacts,
   Hub-owned SSH identity, and inert local lifecycle record. Prove Controller
   administration is independent of the Hub and that Hub failure cannot block
   exact ownership-proven local deletion; retain a bounded pending-reconciliation
   record until an exact retry removes the Hub-owned target state. Repeat from
   every durable boundary and from a route-absent retained lifecycle profile. Verify
   granular component removal does not trigger this cascade and that shared
   Hub/Controller workloads/stores, provider/project registrations,
   notification policy, unrelated routes, and unrelated environments remain.
   Inject failure after owned workspace creation during network realization and
   admission opening. Require retained resource proof, failed environment state,
   closed admission and visible partial recovery inspection. Retry or stop must
   reobserve exact ownership before settling that failed attempt; full removal
   must clean its owned resources and inert journal. Unknown or crossed resource
   proof and unrelated partial attempts must remain unresolved. Preserve the
   selected workspace/history through a successful retry.
   For Radio, round-trip the exact local enable/ensure/status/provider-installation
   registration/project-channel registration-detachment/stop/disable/panic/
   uninstall/remote-lifecycle-enable-disable operations
   and `RadioOperationResult`. Prove enable resolves redacted-before-plan token
   references into Hub-only mounted secret handles without prompting and never
   serializes values. Reject missing/malformed secret references, wrong
   provider/project/channel/environment/plan identities, stale registrations,
   destructive uninstall without local authorization, and every
   provider/Hub/agent caller. Prove CLI and Hub lifecycle use the same Controller
   inventory and only private administration can register prepared inputs.
   Prove ordinary Radio setup/admin
   operations return without leaving a resident `spacesuit` process; only
   strong-mode enforcement may require its existing native worker. The operation
   set must equal the current closed schema.
   Stall provider, agent-session/app-server, and Controller I/O separately and
   prove local Hub status, route-unavailable, and unregister administration
   remain bounded. Prove local stop waits for exact-route worker quiescence
   before backend mutation and local relaunch exact-registers/revalidates before
   reporting Radio ready.
   Compare the normalized no-subcommand and explicit-launch request fixtures for
   exact equality. Round-trip both values of the closed launch `connect`
   boolean and omitted versus explicit session selection; omission and
   explicit `default` must normalize identically. Round-trip a
   project-scoped, plan-free `InitOperation` with
   template exactly `spacesuit-default/11`, plus its ordered six-file
   `InitializationManifest` and `InitializationOperationResult`. Require paths
   `.devcontainer/spacesuit.yaml`, `.devcontainer/spacesuit.compose.yaml`,
   `.devcontainer/Dockerfile`, `.devcontainer/.dockerignore`,
   `.devcontainer/devcontainer.json`, and `.devcontainer/.gitignore`, UTF-8
   content ending in LF, exact positive byte lengths,
   content digest, template ID/version, manifest digest, project ID, and
   applied state. Require a successful init outcome to carry `applied: true`
   and the initialization result family, never an environment result. Reject
   an unknown template, extra or renamed file, missing or second file, missing
   content, invalid digest/length shape, successful false-applied result,
   plan-bearing, environment/global-scoped, overwrite-permitting, or backend/
   credential-bearing init variants.
4. Exercise each exact enforcement tuple. Healthy requires open gates, no
   unverified origin, a current installed-state inspection proof, and a passed
   unchanged-plan aggregate. Quiescing requires closed gates and an in-progress
   running, pausing, or unverified origin. Critical-uncontained requires closed
   gates and an explicit `criticalReason`. `origin-halt-unverified` requires a
   running or unverified origin. `traffic-cutoff-unverified` accepts that inventory
   or an inventory consisting entirely of independently proven paused/stopped
   origins. The latter reports halted compute with incomplete shutdown verification;
   the warning remains until both cutoff and complete halt are verified. Quiesced
   accepts only verified cutoff and independently proven paused/stopped origins.
   Recovery-verification accepts
   only proven paused/stopped origins, closed gates, and one internally
   consistent typed aggregate containing stabilized-health,
   and realized-state-inspection checks. Degraded on either backend has historical
   admission, blocked starts/credentials and attachments limited to the authenticated
   same boot; its binding cannot authorize a replacement or change of authority.
5. Accept a no-proof unverified observation. Reject one carrying a proof or
   evidence; healthy with an unverified origin or no current denial proof;
   quiescing/recovery with an open gate; critical-uncontained with a missing or
   unknown reason, or with `origin-halt-unverified` and only proven paused/stopped
   origins; a quiesced containment claim while cutoff is unverified; quiesced with running, pausing, or unverified
   origins; recovery with runnable origins, a changed-plan binding, missing inspection,
   substituted check kinds, or inconsistent aggregate verdict;
   and healthy before the aggregate passes.
6. Run old-reader/new-writer and new-reader/old-writer fixtures for every supported compatibility pair.
7. Regenerate typed bindings and compare schema fingerprints, committed fixtures, redaction behavior, and generated-contract drift.

## Expected results

- All consumers accept exactly the same valid values and reject the same invalid or unsupported values with stable typed errors.
- Canonical public values round-trip without semantic loss and never serialize secret bytes or host-private paths.
- No operation parameters, results, machine payloads, error details, or
  enforcement proofs accept an untyped object; mismatched result families fail
  closed.
- Init request and result fixtures accept only the frozen default template and
  exact ordered six-file manifest shape. They never require, accept, or fabricate an
  environment identity.
- Every durability record has exactly one canonical scope/disposition pair;
  provider contracts cannot receive the host-owned controller journal, and a
  retention record cannot grant destructive authority.
- Full environment removal emits only exact owned cascade receipts and
  converges from route-present, route-absent-profile-retained, and interrupted
  states; stale/crossed generations fail before mutation. Retained stop and
  granular removal do not delete shared installation state.
- Additive and breaking changes follow the declared versioning policy; unsupported major versions fail rather than degrade.
- The provider-root fingerprint changes if and only if the published contract bundle changes.

## Test data

- Schema bundle, `init-template.yaml`, exact initialization request/result
  and manifest fixtures, exact enforcement-state tuple and recovery-
  verification matrices, canonical positive and negative fixtures,
  compatibility-pair fixtures, generated bindings, and secret/path sentinels.

## Evidence / observability

- Schema validation log, per-consumer conformance report, round-trip snapshots, compatibility matrix, fingerprint, and zero redaction leaks.
