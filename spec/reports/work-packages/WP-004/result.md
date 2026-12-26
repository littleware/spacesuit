# WP-004 result: environment images and services

Status: complete after the 2026-08-24 usable-project correction.

## Product slice

- Squash commit `55b8e02f267318cfc4ead61375955d5914f542a3` on `main`
  from [PR 43](https://github.com/spacesuitdev/spacesuit/pull/43), closing
  [issue 42](https://github.com/spacesuitdev/spacesuit/issues/42); corrective branch
  commit `ba04ac0a34a058a38f44091e3abbeb31f7d7edf8`.
- A custom-build configuration now binds its selected source identity and
  context to the exact typed image-build plan.
- One shell-free Docker BuildKit adapter executes only on the explicitly
  selected Docker context, re-proves Dockerfile containment, requests maximum
  provenance and an SBOM, and loads one selected Linux platform.
- The adapter accepts only one immutable structured result whose inspected
  identity, architecture, build ID, and canonical plan digest match exactly.
- Unresolved cache, secret, or SSH handles fail before Docker is invoked. A
  selected build is never replaced by a prebuilt image.
- The existing typed tools, hooks, caches, services, resource bounds, both
  required Linux platforms, artifact verification, and negative contract
  behavior remain intact.

## Native Windows result

Windows 10 x64, Rust 1.94.1, Docker Desktop engine/client 29.3.1, and Buildx
0.32.1:

- `cargo fmt --all -- --check`: pass;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  pass;
- `cargo test --workspace --all-features`: pass, 328 tests; ten explicit
  real-environment cells remained ignored;
- the opt-in WP-004 real Docker test: pass. It built a disposable project
  Dockerfile through the production adapter, inspected the immutable result,
  supplied that exact digest to the existing primary-environment provider,
  started the environment, executed its unique project tool sentinel, and
  removed the exact container, two volumes, image, journal, and temporary
  context;
- injected build failure and unresolved-cache tests returned no image receipt
  and performed no subsequent inspection or activation; and
- `git diff --check`: pass.

The real test exposed and corrected one integration defect: image-build labels
initially used the provider's reserved runtime-ownership namespace, causing the
provider to reject inherited unexpected ownership labels. Build identity now
uses a separate image-metadata namespace; the lifecycle ownership checks were
not weakened.

Trusted specification tooling `agent` validation passed for base
`8ecd0b996baa78afff49c5463a58c644a95c220e` and corrective head
`ba04ac0a34a058a38f44091e3abbeb31f7d7edf8`, enforcement root
`sha256:6d9a782c5c5e9ad13d706fa1e53b6b57b56cd5878677e42f0f5a324c408269bb`;
validator elapsed time was 278,556 ms.

Zero-reference scans passed for tracked files, the complete authored working
tree, every Git-history content/path change, and every ref. Known live Slack
token fragments were also absent.

## Quick macOS result and budget

[Workflow run 32797135296]([historical workflow run])
tested the exact merge commit:

- Apple Silicon `macos-15` job 97650646151: pass in 2 minutes;
- Intel `macos-15-intel` job 97650646401: pass in 3 minutes 31 seconds; and
- GitHub timing: two jobs, 217,000 ms run duration, zero billable macOS
  milliseconds.

The cumulative owner budget therefore remains USD 0.31 used and USD 19.69
available.

## Footprint and boundaries

The correction is six tracked files, 910 insertions and 21 deletions: roughly
half the bounded adapter/core seam and half direct Rust tests. It adds no crate,
dependency, daemon, service, store, protocol, generated corpus, evidence
runner, verifier, or report hierarchy.

WP-005 owns complete workspace/lifecycle command integration. WP-008 owns
resolution of declared opaque cache and credential handles. WP-014 and WP-017
own full physical-host and final multi-architecture supply-chain conformance.
WP-004 contributes its accepted slice to G2 and G3.
