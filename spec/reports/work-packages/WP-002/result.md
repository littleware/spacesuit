# WP-002 result

Status: complete after the 2026-08-24 usable-project correction. The prior
parsing and plan evidence remains valid; the corrective slice proves that the
new complete-project descriptors survive validation and bind to their owning
component plans.

## Product slice

- Squash commit `46462a7ce4f99c76ea3ef3bce9c51dd8112d3478` on `main`
  from `codex/wp-002-configuration-resolved-plan`.
- Corrective commit `5ff3cddc5b766c87c3dc65a82040b55cbe8665a6` on
  `codex/wp-002-configuration-and-resolved-plan`.
- Two Rust product crates only: `spacesuit-core` and `spacesuit-cli`.
- Strict duplicate-key-rejecting configuration loading, the exact frozen
  Draft 2020-12 schema, semantic validation, safe defaults, deterministic
  canonicalization, global target collision checks, hierarchical authority,
  fresh provider observations, immutable redacted plans, plan diffs, policy
  reports, exact Git-context binding, owner-local command binding with one-use
  plan consent, and a closed read-only component-plan consumption seam.
- Active provider decisions now bind the exact provider kind, contract,
  observation snapshot, requested-parameter digest, mechanism, validity
  interval, and evidence digest into the component plan and overall
  fingerprint. Suppressed and disabled Radio paths have no Docker-provider
  dependency; external Kubernetes identity uses its distinct provider input;
  omitted runtime security materializes the restrictive baseline.
- Disabled sharing trees cannot activate dormant grants. Changed grant
  parameters and replaced target claims require stale-authority removal.
  Host-engine mediation binds only digested provider/evidence identity.
- `spacesuit config validate` and `spacesuit config schema` are read-only and
  perform no provider access, source resolution, secret delivery, or mutation.
- The shipped schema now accepts explicit live read/write host inputs and the
  exact upstream-shaped `agents.codex.configuration` object. The new capability is
  present in the closed plan vocabulary, default handling cannot weaken its
  access mode, and workspace, custom-build/tool, projection, and Codex
  descriptor sentinels each change only the expected owning component binding.
- The correction remains inside the existing Rust configuration and CLI
  components and their ordinary product tests.

## Checks

- Native Windows 10 x64, Rust 1.94.1:
  - `cargo fmt --all -- --check`: pass
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass
  - `cargo test --workspace --all-features`: pass
  - CLI human and JSON validation smoke checks: pass
  - CLI embedded-schema byte comparison: pass; SHA-256
    `42C8E0A5A08E3BE98499077E78FA6B3F771C33CFF88C15242A753C3D178738B3`
- Corrective quick native macOS smoke run
  [32791581675]([historical workflow run]),
  Rust 1.94.1:
  - Apple Silicon `aarch64-apple-darwin`: format, Clippy, and workspace tests
    pass; job `97634033292`.
  - Intel `x86_64-apple-darwin`: format, Clippy, and workspace tests pass; job
    `97634033455`.
  - GitHub timing reports USD 0.00 billable for both jobs. The previously
    recorded conservative budget remains USD 0.31 used and USD 19.69
    remaining.
- Focused specification tooling schema, trace, semantic, module, clarification, task,
  readiness, work-package, coverage, code-linkage, drift, interface, and
  arbitration checks: pass.
- Trusted specification tooling bootstrap receipt: passed for base
  `419e31c2ed03c797a3a4629a75aff98cf9f600f4` and head
  `5ff3cddc5b766c87c3dc65a82040b55cbe8665a6`; 334 tooling tests plus schema,
  trace, semantic, work-package, policy, coverage, drift, and interface checks
  passed.

## Footprint and cleanup

- Corrective delta: four tracked files, 273 insertions and 11 deletions; most
  additions are direct Rust acceptance assertions and schema definitions.
- No new crate, process, service, store, dependency, runner, or generated
  evidence hierarchy was added.

## Completion

Every WP-002 acceptance command and required package platform cell passes.
The package contributes its completed result to G2 and G3 and unblocks WP-003.

## 2026-09-10 configurable Codex permission defaults

Status: the bounded correction is implemented and validated on
`c4a9f868cad089dba49e4cb08b7588f112193607`; merge and installation are pending.

- Public-project compilation supplies `approval_policy: never` and
  `sandbox_mode: danger-full-access` independently when omitted. Explicit
  values and unrelated upstream settings are preserved in the resolved Codex
  configuration consumed by existing materialization.
- Changed product files: `crates/spacesuit-core/src/configuration/project.rs`
  and `docs/reference/configuration.md`; 82 added lines, including two
  regression tests covering eight omission and override cases.
- Native Windows, Rust 1.94.1:
  - `cargo fmt --all -- --check`: pass.
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass.
  - `cargo test --workspace --all-features`: pass; existing opt-in integration
    tests remain ignored by this command.
- Full pinned specification tooling validation passed before implementation. The final
  trusted bootstrap passed against base
  `ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd` and the correction commit above,
  with 334 tooling tests and all configured validation gates.
- Native macOS and real-provider qualification were not rerun for this pure
  compiler correction. No new cross-platform or containment claim is made,
  and existing gate verdicts remain unchanged.
- No new dependency, runtime process, persistent store, or schema shape was
  introduced. Build caches are disposable; canonical changes remain local
  under the specification storage policy.

## 2026-12-14 GitHub connector default and CLI opt-out

T007 implementation `34f8e859c866c2daf8f1b794d214d420afa212b6`
uses base `515b1748d1f8cb34643ca0a9b64f889a789e5d7f`. The two-account
private repository check passed after the app was installed for both owners.

- On Apple Silicon macOS with Rust 1.94.1, `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  passed. `cargo test --workspace --all-features` passed 1,727 tests with
  32 ignored and no failures.
- Regression tests verified the managed Codex TOML, precedence, malformed
  inputs, sibling settings and refresh of a saved expansion when the YAML
  is unchanged. `spacesuit config validate` accepted both examples, a new
  local-only project and the local development configuration without
  `GH_TOKEN`. Neither example projects a CLI token.
  `spacesuit config schema --format json` matched the project schema.
- Codex `app/installed` reported GitHub callable when enabled and unavailable
  when disabled. In one temporary container session, the connector returned
  two distinct logins. A private PR read succeeded for an authorized owner.
  A second owner's PR initially returned 404, while authenticated
  `gh pr view` read it with the connector off. After the owner installed
  the app, one fresh session read private PRs through both logins. The
  second PR's head matched the CLI result. A fresh process repeated the
  second read without an override.
- The original base lacked the installed build's read-only
  `authentication.codex.follow_symlink` grant. After integrating WP-016
  at `04dee46`, the combined CLI at `4f57501` validated both unchanged
  live configurations, both examples and filename following with the
  connector enabled and disabled. The CLI and exported schema agreed
  across 36 authentication combinations. No credentials were changed.
  Repeating the three Cargo checks above passed with 1,733 tests passed,
  32 ignored and no failures.
- After integrating the merged authentication, Docker and paging changes,
  the CLI at `08379be` passed the same configuration matrix. Formatting,
  strict Clippy and `RUST_TEST_THREADS=1 cargo test --locked --workspace
  --all-features` passed with 1,738 tests and 32 ignored. The connector
  changes still cover the same 21 paths.
- No new credentials, dependencies, processes or stores are required.
  Native Windows and full provider qualification were not rerun. These
  checks do not establish a deployment or change existing gate verdicts.
