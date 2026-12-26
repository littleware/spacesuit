# WP-009 result: capability compilation and evidence

Result: current product correction implemented; full-workspace replay passed

The implementation remains the previously squash-merged
`21b319bece3e4d697dc62fadf2b354fda7d6ece9` from
[PR 16](https://github.com/spacesuitdev/spacesuit/pull/16). The replay used current
`main` at `5e39275a2242592f9dd046bbb95e9ef26f614bf2` after the corrected usable-
project configuration, projections, authentication, and operations packages.

## Replay outcome

- The one hierarchical grant compiler still produces exact requested,
  effective, realized, verified, and residual authority without a second
  grant model or named profiles.
- Host-engine deny, mediated, and raw intent remain distinct; raw authority is
  reported as expanded and denial is never inferred from configuration alone.
- Runtime-security leaves, dedicated SYS_PTRACE intent, GPU none/all/specific
  selection, private-engine facts, provider identity, parameter digests, and
  stale-grant transitions remain exact and fail closed on substitution or
  widening.
- The real project configuration validates. `spacesuit policy` now performs
  fresh read-only Docker discovery. An environment-scoped report additionally
  requires its existing immutable operation record and exact Docker
  inspection before marking any terminal capability verified.
- Ordinary `default-allow` networking is represented as granted network
  authority while remaining outside strong-network enforcement. It is never
  reported as a verified denial. Explicit `default-deny` remains the sole
  input to the strong network compiler.

## Verification

- Focused authority tests: 5 passed.
- Focused policy/transition tests: 3 passed.
- Raw-suppression and mediated-engine binding tests passed.
- `cargo fmt --all -- --check` passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  passed.
- `cargo test --workspace --all-features` passed.
- specification tooling schema, trace, coverage, and interface validation passed. The
  trusted composite correctly refused to run without externally supplied base
  and enforcement-root pins; no pin was fabricated or self-derived.
- [Quick macOS run 32834812690]([historical workflow run])
  passed the same full workspace checks on macOS 15 Apple Silicon and Intel,
  with zero billable macOS minutes reported by GitHub.

The historical G5 contribution was accepted with WP-010's bounded network
replay. The current product correction is not a new gate claim.

## 2026-08-26 product-path correction

- The real Windows project policy command returned a closed redacted report
  rather than `OPS_PROVIDER_UNAVAILABLE`.
- The environment-scoped replay verified exact host-input, secret, network,
  host-engine, private-engine-denial, and restrictive runtime leaves after
  Docker inspection; unobserved parent/Codex/Radio leaves remained explicitly
  unverifiable.
- The same running environment reached `api.openai.com` (HTTP 401 without a
  credential, proving the expected ordinary route) and the selected Docker
  engine (`29.3.1`). The policy report truthfully showed DNS and egress granted.
- Focused configuration, network-control, policy CLI, formatting, and
  warnings-denied Clippy checks passed.
- The final current-worktree replay passed formatting, warnings-denied Clippy,
  and `cargo test --workspace --all-targets --all-features`: 365 tests passed,
  zero failed, and 14 explicit external-runtime cells remained ignored.
