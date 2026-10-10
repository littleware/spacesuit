---
id: TC-ACC-PROJECTIONS-003
aliases: []
type: testcase
title: Propagate personal Codex instructions through native discovery
status: draft
module: projections
owners: ['@emyhrer']
created: '2026-10-09'
updated: '2026-10-09'
level: acceptance
verifies: [FR-CONFIGURATION-POLICY-001-CONFIG, FR-PROJECTIONS-002-CONTEXT, NFR-PLATFORM-PRIV-001, NFR-PLATFORM-REL-001]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-PROJECTIONS-001-MATERIALIZATION]
use_case_refs: [UC-OPEN-001]
automated_by:
- crates/spacesuit-core/src/configuration/project.rs::tests::personal_instructions_default_to_true_and_require_a_boolean
- crates/spacesuit-core/src/projections/compile.rs::tests::personal_instruction_claims_are_default_enabled_and_exact
- crates/spacesuit-core/src/projections/prepare.rs::tests::personal_instructions_preserve_empty_files_and_validate_private_transport
- crates/spacesuit-core/src/projections/prepare.rs::tests::personal_instruction_capture_uses_requesting_host_home
- crates/spacesuit-core/src/projections/source.rs::tests
- crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs::native_docker_propagates_personal_codex_instructions
---

# TC-ACC-PROJECTIONS-003: Propagate personal Codex instructions

## Preconditions

Use a synthetic local Codex home and repository in a disposable owned Docker
environment. Keep the owner's real personal instructions out of test inputs.
The maintained image contains upstream Codex. Reuse existing file transport,
recorded ownership, source-reader bounds, and Docker test cleanup.

## Cases and expected results

| Case | Input or action | Expected result |
|---|---|---|
| Default | Omit the boolean | Public expansion selects personal instructions |
| Enabled | Explicit true | Same selected targets and behavior as default |
| Disabled | Explicit false and an inaccessible source | No personal-source access or payload |
| Invalid setting | Non-boolean value or unknown field | Existing schema rejects before source access |
| Local home | Override CODEX_HOME, then use the default home rule | Only the resolved local home's two named candidates are selected |
| Missing or empty | No files, or empty files | Missing is a no-op; empty preserves native Codex behavior |
| Source boundary | Link, non-regular, unstable, unreadable, or over existing 16 MiB limit | Existing reader rejects before publication; no private data in errors |
| Personal layering | Synthetic personal, repository, and nested instructions with distinct and conflicting rules | Fresh Codex context contains the expected layers in upstream precedence order |
| Override | Both global filenames, then empty or absent override | Codex selects the non-empty override, otherwise AGENTS.md |
| Refresh | Edit local content, prepare/reconcile again | New session sees the refreshed content at the same target |
| Removal | Delete source or opt out and reconcile | Only unchanged previously recorded personal copies are removed |
| Destination boundary | Pre-existing unowned file, modified owned file, symlink, or directory at either personal target | Visible failure preserves the conflicting file and prior complete targets |
| Remote transport | Serialize, deserialize, and validate prepared inputs | Private bytes survive; validation requires exact configured claims without host reads |
| Privacy | Add unrelated home files and inspect safe diagnostics | Adjacent files are not copied; content and source paths stay out of Debug/logs/images |

## Verification and evidence

Run focused configuration/source/transport tests and a real Docker reconciliation
test using the production preparer and provider. Prove upstream instruction
discovery by inspecting the fresh Codex session's actual instruction context or
an observable response to the synthetic rules; a copied file alone is insufficient.
Exercise update, opt-out, override removal, and destination conflict preservation.
Keep one concise secret-free WP-008 report with exact commands, observed outcomes,
and any unproven claim. Remove only resources created by this replay.
