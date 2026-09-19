---
id: TC-CON-RADIO-003
aliases: []
type: testcase
level: contract
title: Preserve pinned Codex command and model catalog parity
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-08-24'
verifies: [FR-RADIO-010-CATALOG-CONTROLS]
spec_refs: [SPEC-RADIO-003-MISSION-CONTROL]
use_case_refs: [UC-MISSION-CONTROL-001]
automated_by: []
---

# TC-CON-RADIO-003: Preserve pinned Codex command and model catalog parity

## Preconditions

- The exact pinned Codex source revision and generated app-server schema are
  fixed as release inputs.
- The reviewed command-disposition table and fake `model/list` responses exist.

## Steps

1. Extract every built-in command, canonical string, alias, inline-argument
   rule, task-state availability rule, and platform visibility rule from the
   pinned client source.
2. Compare the result with the Spacesuit disposition table and fail for any
   missing, extra, renamed, or changed entry.
3. Invoke each applicable exact operation and Slack-native equivalent; verify
   terminal-only entries return their explicit client-only result and unknown
   entries never reach model input.
4. Feed ordered model catalogs containing hidden entries, different efforts,
   defaults, service tiers, removals, and reordering. Verify presentation and
   turn settings preserve current server semantics without hard-coded values.
5. Exercise stale model/effort buttons, command aliases and arguments, commands
   unavailable during an active turn, and the literal-message escape.

## Expected results

- Every pinned command is classified exactly once and catalog drift blocks the
  compatibility check until reviewed.
- Applicable textual and visual controls share one typed operation path.
- Models and efforts come only from the exact live server catalog and stale or
  unsupported selections fail before turn start.

## Test data

- Pinned and mutated command enums; aliases; Unicode/spaced arguments; several
  heterogeneous model catalogs; stale views; and model-forwarding spies.

## Evidence / observability

- Source/schema revision, command and model catalog digests, complete
  disposition report, typed request snapshots, and zero-forwarding negatives.
