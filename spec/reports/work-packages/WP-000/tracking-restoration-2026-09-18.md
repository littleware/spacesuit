# WP-000 tracking restoration, 2026-09-18

The owner reversed the temporary private-repository decision. PR 100 restores
all 700 authored specification/tooling inputs from merged private main
`f22c1b6ea1837605a609bab32d61398fdd2cee81`. No product runtime changes are included.

## Preservation

- The import contains 489 canonical files, 166 specification tooling files, 42 skill files,
  the existing CLI wrapper, and two policy/ownership files.
- All 700 files were byte-verified before amendment. The final import retains
  693 identical Git blobs; six canonical documents change current storage
  governance, and CODEOWNERS gains one explicit policy-file ownership rule.
- All validator code and tests are unchanged. Mixed tool line endings are
  preserved. Generated views, caches, credentials, and bulk evidence remain
  untracked.
- A verified local Git bundle preserves all 28 refs and complete private-repo
  history. The four unmerged WP-022 design files match existing product draft
  PR 92 byte for byte. Original local specification snapshots remain intact.
- The obsolete private-fetch action is removed. After merge and artifact
  verification, the temporary repository and its Actions credential can be
  retired under the owner's explicit instruction.

## Validation

An ordinary clean clone contains the canonical schema used by Rust tests;
no ignored specification materialization or private credential is required.

- Native Windows: formatting, strict Clippy, and the full locked workspace
  suite pass; 972 passed, zero failed, 16 ignored.
- Hosted Windows: the same checks pass in run 35408551214.
- Hosted Apple Silicon and Intel macOS: run 35408549655 passes, with 1,069 tests
  per architecture, zero failed, and 16 ignored each.
- The candidate run builds all three native ARM64 images. Its AMD64 image job
  fails on HTTP 403 from the upstream GitHub Codex release metadata URL. No
  image is published; this workflow is not recorded as a qualification pass.
- Secret scanning reports no imported-spec/tool findings. The two pre-existing
  product findings are synthetic credentials in Rust test fixtures.
- All 336 unchanged specification tooling tests pass after adding the explicit CODEOWNERS
  rule required for the now-tracked policy. Schema, traces, arbitration,
  modules, ownership, clarifications, semantics, coverage, code linkage, and
  interface checks pass against the restored baseline at `c0327c6`.
- The clean clone's complete command returns zero, but five diff-based checks
  skip because its single-branch clone has no `origin/main`. This is a baseline
  audit, not proof that the migration PR passes every diff-policy gate.
- Focused WP-000 tasks, readiness, and sensitive-change checks against actual
  product `origin/main` pass. Its inherited deferred-pool delta lacks a
  verifying testcase. Interface comparison against the pre-restoration product
  base reports six inherited historical findings; no interface bytes or
  versions were changed to silence them.

The previous enforcement root was reproduced before amendment. Only the
owner-directed AGENTS storage rule and explicit CODEOWNERS policy rule change
within that root. The reviewed result is
`sha256:d96f2225ada699527ec04f5b0f7a8a3243e66924c5cbf5f03eaa9f597d2bb3a5`.
No validator policy or acceptance requirement was weakened.

Physical platform, client, sustained-use, security inventory, signing, and
release qualification remain separate required work.
