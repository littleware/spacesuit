# Release input review, December 15

**Hold the release.** Local checks against private `c1d7c05` and the release
input amendment exercise TC-SEC-PLATFORM-009. No installation, publication
or signed release qualification was performed.

- `RUST_TEST_THREADS=1 cargo test --offline --locked --workspace --all-features --no-fail-fast`
  passed 1,746 tests with 32 ignored. Formatting and strict all-target,
  all-feature Clippy passed. The 1.94.1 minimum compiled the refreshed lock.
- `cargo audit --file Cargo.lock` and the same check for
  `release/cargo-about/Cargo.lock` reported no advisories or maintenance
  warnings at RustSec `08315c0b07ae3f8e37f2f7190b85db060a972f18`. The 368
  workspace entries include 358 registry archives with verified checksums.
  The separate 219-entry notice builder lock replaces the vulnerable graph
  published with the tool. The Alpine compiler index returned zero high or
  critical OS findings on both architectures. The optional development
  toolchain donor has Debian findings. The development container takes only
  its Rust directories. Do not use that image as a release builder.
- Cosign verified the base indexes. Checks against local ARM64 image exports
  reproduced inaccessible inventory directories, then passed after the mode
  correction. The actual APK databases matched the packaged inventories.
  Govulncheck 1.11.0 found no affected symbols in the copied gh and Docker
  binaries. The existing Controller uses owner-only state and a Docker
  endpoint with UID 0, a read-only root, no new privileges and dropped
  capabilities. Retain the privileged-host trust boundary in risk review.
- `python3 -B release/codex_inputs.py` resolved both latest and the explicit
  tag to `rust-v0.177.4` at `50c90d2e9294930c2a5ee77eb106498f1e2a096e`.
  SHA-256 of the upstream lock was
  `0cc3dc3dd8dd7a0941d6b8412ce6f915186345ee171011d92cc0a035a43ae6ab`.
  Local ARM64 builds accepted the matching identities and rejected the other
  architecture's hash and a different source commit.
- The preflight command in `release/README.md` rejected the candidate.
  Trivy 0.77.0 reported four high findings in the Codex lock, zero in the
  product and notice locks. The affected packages are aws-smithy-json
  0.61.9 (CVE-2026-18140), gix 0.89.0 (GHSA-q54r-jf2p-rfr2),
  hickory-proto 0.25.2 (GHSA-3v94-mw7p-v465) and hickory-resolver 0.25.2
  (GHSA-5j98-2g5x-46v6). All four and the seven packages in the prior
  23 RustSec matches occur in the CLI's regular dependency graph on both
  Linux musl targets. Used `cargo tree --edges normal -p codex-cli --target`
  on a disposable source copy with the exact V8 revision as a path dependency
  to avoid fetching browser submodules. The only other lock differences were
  local workspace versions from the release manifest. The graph describes source dependencies.
  Linked binary contents and reachability remain unverified.

Keep #264 open for a clean upstream input, exact signed package and bottle
checks, provenance, and final artifact qualification. The earlier Windows
and Kubernetes qualification stands.
