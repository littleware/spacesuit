# WP-008 T005: personal Codex instructions

Date: 2026-10-09 (America/Los_Angeles). Issue: [185](https://github.com/littleware/spacesuit/issues/185).
Result: implementation and focused acceptance passed. Merge is outside this request.

`agents.codex.personal_instructions` defaults to true. The native preparer reads
only `AGENTS.md` and `AGENTS.override.md` from the requesting user's Codex home,
preserves their bytes and names, and uses existing private projection transport.
The provider publishes mode-`0600` copies and preserves unowned or changed
destinations. Explicit false avoids personal-source discovery and removes only
unchanged recorded copies. No dependency, wire type, process, or store was added.

## Verification

Native Windows host, Docker Desktop `desktop-linux`, Linux amd64 image
`sha256:3553e3305334b178251eb7f3347704b213583d7d718cca83a72b2c49a0245c97`,
upstream `codex-cli 0.153.2`. Inputs were synthetic; no model credential was used.

Commands run from the worktree:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p spacesuit-core --all-features personal_instruction
cargo test --workspace --all-features --quiet
cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_propagates_personal_codex_instructions -- --ignored --exact --nocapture
```

All passed. The normal workspace suite passed 1,127 tests with 22 opt-in tests
ignored; the new Docker test above passed separately. That test selects its
context/image through `SPACESUIT_WP008_DOCKER_CONTEXT` and
`SPACESUIT_WP008_DOCKER_IMAGE`. Its child process sets a disposable synthetic
`CODEX_HOME`; the workspace suite also used an empty synthetic Codex home.

Observed acceptance for `TC-ACC-PROJECTIONS-003`:

- Default/explicit enable, opt-out, boolean schema, exact exclusive claims,
  parent suppression, and target collisions pass.
- Explicit local Codex-home capture and native-home resolution pass. Missing
  and empty files, byte preservation, adjacent-file exclusion, and redacted
  diagnostics pass. Shared reader tests cover oversized and changing files;
  native Windows tests also reject symlinks and unreadable shared files.
- Private serialization preserves both file contents and empty files. A
  receiving process with an unavailable Codex home validates the captured
  snapshot. Wrong target paths, modes, and disabled claims are rejected.
- Real Docker publication uses `0600`. Fresh upstream session instruction
  context selects the non-empty override, falls back for empty/absent override,
  and orders personal, repository, then nested guidance. Editing, deleting,
  and disabling propagation produce the expected new-session context.
- Unowned override files, directories, and symlinks fail before changing the
  prior personal copy. Modified owned content blocks both refresh and removal.
  Source deletion and opt-out remove unchanged owned copies only. Host files
  and repository instructions remain intact.

Full trusted specification tooling validation passed before implementation at
`d3236d43f949f86fa5c91605b59458c565e1f70a`. Focused schema, trace, interface,
task, readiness, and code-linkage validation also passed after implementation.
The final full gate runs after this report is committed; the pull request
records its receipt for that immutable head. Its invocation is:

```text
python -X utf8 -I -B $baseBootstrap --repo-root $worktree --git-executable $trustedGit --base-commit 829ca5fe0edb000c678393e00091b1a9075d3abf --head-commit $headCommit
```

`$baseBootstrap` is the byte-exact `.github/spec-tools/bootstrap.py` extracted
from that base commit outside the worktree. The expected enforcement root is
`sha256:0a88db4ea3999118e9b91c39a9fa4c047307d1fac0360725a6e23d2ddb81a80a`.
Private executable and worktree paths are intentionally omitted.

## Changed files and remaining scope

- Configuration: both shipped schemas, the canonical configuration interface
  and schema, and `crates/spacesuit-core/src/configuration/project.rs`.
- Capture/validation: `crates/spacesuit-core/src/projections/{compile,contract,mod,prepare,source}.rs`.
- Publication: `crates/spacesuit-provider-docker/src/provider.rs` and its
  `tests/docker_foundation_smoke.rs` acceptance test.
- Shared fixture isolation: `tests/fixtures/configuration/valid/minimal.yaml`
  and its consumers in core `configuration/plan.rs` and `workspace/compile.rs`.
- Documentation/contract: the files/environment guide, configuration reference,
  WP-008 specification/plan/tasks and registry, FR-PROJECTIONS-002-CONTEXT,
  SPEC-PROJECTIONS-001-MATERIALIZATION, and TC-ACC-PROJECTIONS-003.

The Docker replay removed its owned resources and synthetic source/session data.
No transcript or bulk evidence is retained. Ordinary build caches are disposable.
The check inspected actual instruction context; it makes no online model-response
claim. Existing sessions do not reload instructions automatically; users launch
or reconnect and start a new session for refreshed guidance. No macOS replay or
broader release-gate advancement is claimed. Review and merge remain manual.
