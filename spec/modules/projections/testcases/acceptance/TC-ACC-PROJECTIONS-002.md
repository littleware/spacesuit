---
id: TC-ACC-PROJECTIONS-002
aliases: []
type: testcase
title: Apply optional custom Codex commit attribution
status: draft
module: projections
owners: ['@emyhrer']
created: '2026-08-28'
updated: '2026-10-12'
level: acceptance
verifies: [FR-CONFIGURATION-POLICY-001-CONFIG, FR-PROJECTIONS-002-CONTEXT, NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-ENVIRONMENT-001-DEFINITION, SPEC-PROJECTIONS-001-MATERIALIZATION]
use_case_refs: [UC-OPEN-001]
automated_by: [crates/spacesuit-core/src/configuration/project.rs::tests::public_commit_attribution_accepts_only_a_nonblank_control_free_identity, crates/spacesuit-core/src/projections/prepare.rs::tests::commit_attribution_renders_one_managed_synchronous_bash_hook, images/base/commit-attribution-hook.rs::tests, crates/spacesuit-provider-kubernetes/src/runtime/storage_tests.rs::managed_requirements_follow_strong_intent_across_retained_starts, crates/spacesuit-provider-kubernetes/src/runtime/seed_tests.rs::managed_requirements_check_image_collisions_before_seeding_and_preserve_retained_data, crates/spacesuit-runtime/src/installation/live_tests/model/strong.rs::registered_strong_model_work_continues_after_next_start_update]
---

# TC-ACC-PROJECTIONS-002: Apply optional custom Codex commit attribution

## Preconditions

- The maintained image contains the root-owned mode-`0555`
  `/usr/local/bin/spacesuit-codex-commit-attribution-hook`.
- Test projects cover absent, valid ASCII, Unicode, blank, control-bearing,
  removed raw upstream, and native-default attribution configurations.
- A disposable owned Docker environment can inspect managed Codex hooks and
  requirements files without retaining project or credential content.
- The WP-026 strong Kubernetes fixture exercises its read-only bootstrap-file
  realization of the same prepared intent.

## Steps

1. Compile absent and configured public values and inspect the private plan and
   generated user `config.toml`.
2. Render configured identity into the managed requirements intent and verify
   the instruction, hook feature, one synchronous `PreToolUse` Bash handler,
   fixed command path, and lowercase UTF-8 hex argument.
3. Feed the helper direct `git commit` and `git -C <path> commit` commands with
   `-m`, `--message`, and `--trailer` forms using exact, ASCII-case-varied-key,
   Unicode, quoted, duplicate matching, empty, wrong, and mixed trailers.
4. Feed it no-trailer commits, searches, log queries, unrelated Git commands,
   unrelated shell commands, substitutions, aliases, indirect message files,
   uncertain syntax, malformed JSON, and oversized input.
5. Reconcile configured, updated, and removed intent against absent, owned,
   unowned, drifted, symlink, and non-regular target/state combinations.
6. Start the latest resolved maintained image and query `hooks/list` while one
   unrelated hook source is present.
7. Repeat the coexistence cases with native backend attribution enabled and
   with no custom value.
8. In strong Kubernetes, exercise absent, first configured, changed and removed
   intent across retained starts. Verify the exact immutable ConfigMap identity,
   read-only file mount, root UID, mode and digest without sudo. Reject original
   image path collisions and links before the mount hides them, including when
   adding requirements to an already seeded environment. Refuse foreign ConfigMap
   replacement or content drift; preserve sibling files and unmanaged image
   requirements when no custom value is selected.

## Expected results

- Absence creates no managed instruction, requirements intent, handler, or
  feature pin and leaves native attribution untouched.
- A configured identity appears only at private `codex.commitAttribution` and
  in escaped managed requirements; it never appears in user `config.toml`.
- Blank/control-bearing values and raw
  `agents.codex.configuration.commit_attribution` are rejected before I/O.
- No visible trailer and every matching visible trailer are allowed. Any
  visible empty or mismatching trailer is denied with the exact required
  trailer. Matching duplicates are allowed.
- Malformed or uncertain input, indirect forms, searches, logs, unrelated Git,
  and unrelated shell operations fail open and are never executed by the
  helper.
- Reconciliation creates, updates, and removes only an unchanged owned regular
  file; collisions, links, non-regular files, ownership mismatch, and drift
  fail visibly without overwriting or deleting them.
- Docker publishes managed requirements before starting any Codex process.
  Default Kubernetes admits a childless boot, then completes shared input and
  initial authentication publication before the first Codex/sshd start and
  supported client access. Existing same-boot, same-policy connections may
  continue during a recheck.
- Strong Kubernetes changes apply at the next Pod start through the owned
  bootstrap object, with verification before opening the supervisor. The running
  file stays read-only, and verification neither grants root nor starts another
  helper or service.
- `hooks/list` reports the handler as managed, trusted, enabled, and
  synchronous while unrelated hooks remain present and managed-only mode is
  absent.
- With a different native default, the visible native trailer is denied and
  the configured trailer is allowed. Without a custom value, native behavior
  remains unmodified.

## Test data

- Generated identities and command strings only; no owner credential, Git
  history, or user-authored content is retained.
- Bounded JSON fixtures cover direct recognized forms and conservative
  fail-open boundaries.

## Evidence / observability

- Focused Rust test outcomes, exact file type/owner/mode and digest decisions,
  one concise live `hooks/list` result, and a zero-match scan of user
  `config.toml` for the configured identity.
