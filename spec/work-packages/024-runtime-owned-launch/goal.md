# Autonomous implementation goal

The owner activated this goal on 2026-09-26 by directing full implementation
and testing of PR #165. Read the whole WP-024 bundle and AGENTS.md. Start
production implementation only after T001 records owner acceptance and full
canonical validation. The owner has selected default-allow first, native
strong enforcement retained, and Kubernetes/strong runtime ownership later.

## Goal prompt

The owner's 2026-09-28 correction removes environment adoption, ownership
migration, migration backups and downgrade/rollback machinery from WP-024.
The existing running environment stays untouched. Implement Controller-owned
launch/lifecycle for new environments, remove duplicate default-allow paths,
then qualify that implementation. No migration or rollback code or test gate
is required. This supersedes earlier rollout requirements and progress notes.

Implement WP-024 runtime-owned default-allow launch through T008. A registered
project with zero environments must launch and perform useful work from Slack
with no native Fresh worker, launcher or Desktop participating. Native launch
updates its published definition by default; the opt-out flag and explicit
registration follow the exact specified semantics. Use one shared lifecycle,
retain native strong-mode support, leave existing work untouched, and prove
failure recovery and selected cleanup.

Preserve registered engine-accessible RO/RW live mounts without a native client.
Add `authentication.codex.mode: live|copy`, default live when auth is selected;
keep the rest of the Codex home independent and preserve existing applied modes
until explicit reconfiguration. The owner already approved this amendment.
Extend C01/C07 and the small I15 file-byte fixture; do not add AWS/AKS or online
Codex-auth tests. A01/A02 remain the existing runtime launch/task journey.

Stay within the accepted architecture and test matrix. Do not add Kubernetes,
a Docker network service, a token broker, a database, a new runtime dependency,
Desktop UI automation, mobile tests, public publishing or release qualification
work outside this package. Future release tags must be SemVer. Keep repositories
private. Run Windows builds locally; spend no GitHub Actions or API-model budget
without a new explicit allowance.

## Loop and progress rule

1. Read the next unchecked dependency-eligible task and its exact acceptance
   cases. Check git state and preserve unrelated changes.
2. Implement the smallest coherent slice, including tests that assert its user
   behavior or authority boundary. Defer verification until T005 and T007 implementation is complete, as directed
   by the owner; then run focused tests followed by required full qualification.
3. Inspect failures. Fix production causes without weakening tests, adding broad
   retries/fallbacks or recording fake live evidence. A known unsupported input
   receives the specified visible result.
4. Commit a tested slice with concise progress and update the single case ledger.
   Do not create a report per test or repeatedly run full builds unchanged.
5. Proceed until all Windows/automated cases and cleanup pass. Stop for a material
   architecture/authority expansion, missing external account/machine, or an
   actual conflicting canonical requirement; record the precise blocked case
   and continue independent eligible work.
6. At completion report exact source, tests, images, PR, lifecycle
   evidence, cleanup, and remaining physical Mac/mobile cells. Do not conflate
   Windows completion with full cross-platform or public-release readiness.

## Commands and test entry points

These four new Rust targets are planned and must be added by implementation;
they do not exist at the design checkpoint. Each test names its canonical
testcase ID and case ID. Default invocations run deterministic tests only.

```text
cargo test --locked -p spacesuit-core --test runtime_launch_contract
cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch
cargo test --locked -p spacesuit-provider-docker --test runtime_launch_security
cargo test --locked -p spacesuit-cli --test runtime_launch_acceptance
```

Live variants are explicit ignored tests named with `live_` and a required
task-owned fixture descriptor. The test must refuse missing/production/default
installation identifiers. The descriptor contains only IDs, local image
identities and safe paths; secrets are provisioned separately through private
input. The implementation documents the exact descriptor schema and command
before any live test runs. No automatic online model calls in Cargo tests.

```text
cargo test --locked -p spacesuit-provider-docker --test runtime_owned_launch live_ -- --ignored --test-threads=1
cargo test --locked -p spacesuit-provider-docker --test runtime_launch_security live_ -- --ignored --test-threads=1
cargo test --locked -p spacesuit-cli --test runtime_launch_acceptance live_ -- --ignored --test-threads=1
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-targets --all-features
```

Run the trusted full specification bootstrap exactly as described in
`.github/spec-tools/README.md`, using the trusted base-extracted script and
absolute physical Git/Python executables. Never refresh trust digests just to
make a check pass. Generated views remain untracked.

## Required ledger

Track C01-C12, I01-I11/I15-I16, S01-S07/S09-S10 and A01-A08/A10 in the single WP-024 result as
passed / failed / unverified, with command or concise observation. Attach
automated test paths only after tests exist. Include mode, platform, image and
source identity. Live Mac and mobile remain separate from Windows results.

Record cleanup even on failure: exact temporary runtime resources, temporary
input/credential objects, project/channel registration and local fixture paths.
Do not scan or prune the user's entire Docker installation. Do not stop or
modify unrelated Project B work. If an owned resource cannot be cleaned safely,
name it and preserve ownership information for targeted recovery.

## Completion boundary

All accepted Windows and deterministic cases passed, one actual authorized
Slack task changed a file and continued the same thread through Remote,
native strong-mode regressions passed, and fixtures removed. Physical Mac handoff is ready with exact commands.
The result states unavailable client-only configurations and any provider-specific
file-replacement limitation. Shared auth bytes do not claim online token-renewal
qualification. Kubernetes shared writable credential storage remains deferred.
No sustained-use quota is added.
