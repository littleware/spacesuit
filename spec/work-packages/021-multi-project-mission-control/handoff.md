**PR 86 completes the provider boundary and automatic Radio setup for WP-021.**
With Radio enabled and an authorized Slack app/bot token pair plus owner user ID
in the project's `spacesuit.yaml`, ordinary launch identifies that actual project,
starts the Hub, verifies Slack, reuses or creates its private channel, invites the
owner, repairs SSH material and reconciles registrations without another prompt
or setup command. Relaunch through an existing network controller also rechecks
the current configuration and environment registration.

Interrupted setup retains its intent and observed channel. Archived channels
that Slack cannot unarchive are replaced automatically. Established preferences,
environment defaults, accepted work and unrelated registrations remain intact.
Missing SSH public halves are recovered from valid private keys; private-key
loss or changed trusted host pins uses an exact journaled credential successor.
Old credentials remain until their exact retained routes and admitted work
have moved forward.

The shared provider contract is **v5**: generic identity and transport, signed
interaction provenance, complete existing work/owner workflows and Slack-owned
rendering. This corrects the first continuation's missing version increment.
Private readers accept actual v3/v4 retained wire records and Hub v1/v2/v3
metadata; current writes use provider v5 and Hub v4. Job/delivery IDs, deduplication,
watermarks, pending replies, attachment targets, Settings authority and expiry,
New task IDs and progress signatures retain their original semantics.

Runtime management now has one authority: the Controller selects its internal
revisions, while the Hub consumes current capabilities without a duplicate
lifecycle-profile registry. Direct client discovery and connection to a running
owned app-server do not require registration synchronization.

The installed environment carrying the owner's phone session remains running.
The latest 2026-09-18 native Windows run passed Controller installation and
first/repeated launch with environment, Radio and remote lifecycle Ready.
Both matched candidate services are healthy; the repeated launch reused the
same environment and app-server identities/generations. The earlier native
installation-lock holder remains unidentified and is tracked separately in
[issue #93](https://github.com/littleware/spacesuit/issues/93). The implementation
and required native launch check are ready for merge. Broader physical-platform
qualification, disruptive native fault tests and aggregate G8R/G10/G9 acceptance
remain separate.

## Container continuation

The initial handoff supplied canonical context only. Its implementation baseline
is `6f40869c5e3c6d2b82b1dbbf99b399360c6fbca9`, following merged PR #85 at
`ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd`. The 2026-09-10/11 continuation implements
the bounded review decisions in the current plan. Historical dated report
sections do not supersede this continuation or establish native gate acceptance.

### Read these documents first

- [Specification storage and lifecycle](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/README.md)
- [Work-package registry and accepted entry conditions](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/README.md)
- [WP-021 specification](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/spec.md), [plan](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/plan.md), and [tasks](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/tasks.md)
- [Provider v5 interface](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/system/interfaces/radio/IFC-RADIO-PROVIDER-001.md) and [machine-readable schema](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/system/interfaces/radio/schema.json)
- [Control-plane architecture decision](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/system/architecture/adr/ADR-022.md)
- [Current package evidence and limitations](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/reports/work-packages/WP-021/result.md)
- [G8R contribution](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/reports/gates/G8R/WP-021-contribution.md), [G10 contribution](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/reports/gates/G10/WP-021-contribution.md), [gate definitions](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/system/gates.yaml), and [scope dispositions](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/system/scope.yaml)

The [supporting-context archive](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/handoff-context.tar.gz)
contains the remaining canonical requirements, designs, testcases, schemas,
dependency and gate reports, plus the complete unchanged pinned specification tooling
skills, authoring framework, validator, policy, and CODEOWNERS. The complete
supporting graph is included because the validator checks references and entry
conditions across the canonical tree. It is existing text source, not build
output or a generated evidence corpus. specification tooling's existing import provenance
and license classification are retained in `spec-tools/provenance.yaml`.

Archive SHA-256: `059673035f5b752382ebc3f2757049ccef061b8e6d92bffd220614df8bdb1df3`.
Archive inventory: 678 text files; 4,289,569 uncompressed bytes; 1,067,683 archive bytes.
Primary files tracked by the initial draft were omitted from the archive.
The continuation tracks directly amended canonical files; restoration skips
those tracked paths and adds only missing supporting inputs.

### Restore once in a clean checkout of this PR

Run from the repository root in the Spacesuit container. Inspect any existing
local specification/tooling files first; restoration skips tracked files and
refuses to overwrite any other existing file. Do not restore an older snapshot over subsequent
work. Git, the repository Rust toolchain, and Python must be available in the
development environment.

```bash
printf '%s\n' \
  '/spec/' '/spec-tools/' '/.skills/' '/bin/spec-tools' \
  '/.github/spec-tools-policy.yml' '/.github/CODEOWNERS' '/.venv/' \
  >> "$(git rev-parse --git-path info/exclude)"

printf '%s  %s\n' \
  '059673035f5b752382ebc3f2757049ccef061b8e6d92bffd220614df8bdb1df3' \
  'spec/work-packages/021-multi-project-mission-control/handoff-context.tar.gz' \
  | sha256sum --check

python3 - <<'RESTORE'
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import tarfile

root = Path.cwd()
tracked = set(subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0"))
archive = root / "spec/work-packages/021-multi-project-mission-control/handoff-context.tar.gz"
with tarfile.open(archive, "r:gz") as source:
    pending = []
    for member in source.getmembers():
        relative = PurePosixPath(member.name)
        if relative.is_absolute() or ".." in relative.parts or not member.isfile():
            raise SystemExit("Unsafe archive member")
        if relative.as_posix() in tracked:
            continue
        target = root.joinpath(*relative.parts)
        if target.exists() or target.is_symlink():
            raise SystemExit(f"Existing untracked path: {relative}")
        if any(parent.is_symlink() for parent in target.parents if parent != root):
            raise SystemExit("Symlink in restoration path")
        pending.append((member, target))
    for member, target in pending:
        target.parent.mkdir(parents=True, exist_ok=True)
        with source.extractfile(member) as incoming, target.open("xb") as outgoing:
            shutil.copyfileobj(incoming, outgoing)
        target.chmod(member.mode & 0o777)
RESTORE

python3 -m venv .venv
.venv/bin/python -m pip install \
  PyYAML==6.0.3 jsonschema==4.26.0 referencing==0.37.0
```

These exclusions keep restored context and the Python environment out of
ordinary staging; the draft's already tracked canonical files remain tracked.
When implementation changes a restored canonical file, explicitly stage that
exact file with `git add -f`, as authorized by this portable handoff. Do not
stage the complete restored tree, generated views, caches, or temporary files.
Edit canonical files at their original paths; the archive remains the initial
handoff and is not another authored source of truth.

The pinned tools are shipped byte-for-byte; the trust anchor, executable
validation rules, and `AGENTS.md` are unchanged. Full validation must follow
`.github/spec-tools/README.md`. For a trusted image whose physical Git executable
is `/usr/bin/git`, the Linux invocation is:

```bash
spec-tools_base=ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd
spec-tools_repo="$(pwd -P)"
spec-tools_bootstrap_dir="$(mktemp -d)"

/usr/bin/git --no-replace-objects show \
  "$spec-tools_base:.github/spec-tools/bootstrap.py" \
  > "$spec-tools_bootstrap_dir/bootstrap.py"

"$spec-tools_repo/.venv/bin/python" -I -B \
  "$spec-tools_bootstrap_dir/bootstrap.py" \
  --repo-root "$spec-tools_repo" \
  --git-executable /usr/bin/git \
  --base-commit "$spec-tools_base" \
  --head-commit "$(/usr/bin/git rev-parse HEAD)"
```

Verify the selected Git executable is trusted, physical, and outside the
checkout before using that command. If the image uses another location, use
its independently trusted absolute physical Git path; do not select it from
inherited `PATH`. Remove only the newly created bootstrap temporary directory
after the check. A failed bootstrap is a visible blocker, not authorization
to change the trust anchor or weaken a validator.

### Initial implementation checkpoint (completed by this continuation)

1. Read the restored `spec-feature` and `spec-validate` skills and the direct
   references from the existing WP-021 bundle. Map the actual Rust types and
   callers against the v4 schema and invariants. At the baseline,
   `contract.rs` declares v3, `ProviderIdentity` accepts only Slack, and
   `AcceptedProviderCapabilities` hardcodes the existing Slack action set.
   `RadioProviderPort` in `service.rs` is the existing production boundary.
2. Present the smallest concrete identity/action/presentation and retained-state
   transition plan, including affected files and expected build/storage
   footprint. Existing v3 payloads require an explicit disposition; incrementing
   a version constant alone is not completion. Preserve terminal deduplication,
   stable job/delivery identities, history watermarks, routes, and uncertain
   outcomes. Do not invent a new compatibility service or discard retained work.
3. Update only the directly affected canonical plan and test intent, resolve
   any contract conflict with the owner, and pass required canonical validation
   before implementation. Existing WP-021 activation and entry gates apply;
   this handoff does not approve an unreviewed interface expansion or migration.
4. Implement and run focused Rust contract/recovery tests, then the package's
   required formatting, Clippy, workspace, schema, and trusted checks. Record
   exact commands and concise outcomes. New failures or scope expansion may
   require a further bounded plan; source tests do not prove native journeys.
5. Continue this draft with the reviewed implementation and validation results.
   Keep the installed services carrying the owner's phone session running
   during the workday. Stage a candidate for a later deliberate installation;
   defer physical-platform qualification and disruptive live fault tests.

The greater-than-65,536-character response limit, additional providers,
WP-022 rooms, WP-023 remote restricted restart, and new orchestration remain
separate scope. Use one intentional build cache and remove task-owned temporary
resources; retain concise evidence rather than raw transcripts or test corpora.

### Initial handoff validation

Archive members were checked byte-for-byte against their local sources.
The archive and primary documents cover the complete nongenerated canonical
context and pinned tool inputs; member paths are relative regular files and
contain no links. The targeted credential-pattern scan found no matches.

The first full check exposed two task sections stored out of order in the
previously local WP-021 list. This handoff orders T001 through T010 and
preserves each task's text, identifier, and dependencies.

The initial handoff contained no runtime changes. This continuation supplies
the implementation and automated evidence below; the package reports retain
historical native observations and their open qualification cells.

### Implementation validation (2026-09-10)

This is the first implementation checkpoint. The automatic-launch results below
supersede its provider version, final test counts and packaged candidate.

The changed Radio source files are grouped by responsibility:

- `contract.rs`, `provider_requests.rs`, `service.rs`, and `lib.rs` implement
  strict v4 records, shared owner workflows, accepted capability profiles and
  the narrow provider port.
- `storage_compat.rs`, `state.rs`, `hub_state.rs`, `controller.rs`, and
  `attachment.rs` preserve historical retained work and exact admitted authority.
- `hub.rs`, `mission_control.rs`, `slack.rs`, `slack_render.rs`, and
  `slack_transport.rs` connect shared requests/projections to native Slack,
  retain stable native submission identities and require signed lifecycle
  selection. Capability acceptance follows the authenticated Socket Mode hello
  and repeats identity checks on reconnect.
- Five small JSON fixtures in `crates/spacesuit-radio/src/fixtures/` were
  captured using the unmodified baseline `6f40869c5e3c6d2b82b1dbbf99b399360c6fbca9`.
  They contain synthetic provider, controller, Hub, attachment and creation
  identity records. The workspace's existing JSON Schema library is reused as
  a Radio test dependency in its manifest and the lockfile.
- The provider interface/schema, WP-021 spec/plan/tasks/handoff, Radio core,
  Slack and Mission Control specifications, and TC-CON-RADIO-001 and
  TC-SEC-RADIO-004 contain the directly affected contract and test amendments.

Validation commands and outcomes:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  passed.
- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  1,020 passed, no failures, 15 explicitly ignored; Radio contributes 447
  passing tests. Contract tests validate actual serialized records against the
  canonical schema, and recovery tests restore historical encrypted spool
  records and metadata under their original identities.
- `cargo test --locked -p spacesuit-radio --lib pinned_upstream_command_source_matches_reviewed_table -- --ignored`:
  passed separately, bringing the total to 1,021 passing tests. The remaining
  14 ignored tests require selected Docker/native, public Git or SSH fixtures.
- The trusted bootstrap command above passed before implementation and on the
  final amendment against base `ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd`, with
  validator exit 0 and enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
- The restoration snippet was exercised in a disposable clean checkout:
  673 archive members matched original bytes and modes, five tracked canonical
  amendments remained intact, and repeat extraction refused existing untracked
  files. The task-owned checkout was removed.
- `docker build --platform linux/amd64 --progress plain -f images/radio-hub/Dockerfile -t spacesuit-radio-hub:pr86-206f8eac3572 .`:
  passed using the existing Dockerfile. The local candidate uses UID/GID
  `10001:10001` and the existing `tini` entrypoint.
- `docker run --rm --network none --read-only --cap-drop ALL --security-opt no-new-privileges spacesuit-radio-hub:pr86-206f8eac3572 --help`:
  passed. This checks the packaged executable, not a live provider journey.

The remaining manual steps are deliberate installation with the plan's
protected consistent snapshot and writer quiescence, live Slack Web/iPhone
journeys, physical macOS/Windows and remaining architecture qualification, and
native fault/recovery cells. No installed service was replaced. G8R/G10/G9
acceptance remains open, and the greater-than-65,536-character response limit
and additional providers remain separate scope.


### Automatic launch validation (2026-09-11)

This completes T011's implementation and available automated checks. Normal
launch with the supplied valid configuration requires no Radio authorization,
project/channel selection, registration command, invitation, registration code
or SSH-key handling. Explicit disable/panic and foreign-owner boundaries remain.
The native/live qualification below remains unproved; this is not a release-gate
acceptance or a claim that an unavailable external service can always succeed.

Changed implementation files in this continuation:

- Configuration `document.rs`/`project.rs`, both `schemas/spacesuit*.schema.json`
  files, the Slack app manifest and `docs/guides/radio-and-slack.md` add the owner
  input, exact private-channel grants and automatic-launch guidance.
- Native `foundation/launch.rs`, `foundation/controller.rs`, `commands/radio.rs`
  and `commands/runtime.rs` reconcile first launch and cached-controller reuse,
  with exact credential successors in the existing journal. The private native
  controller protocol is 1.5; the resident controller handles normal rechecks.
- Radio `hub.rs`, `hub_state.rs`, `slack_transport.rs`, `slack.rs`, `hub_ssh.rs`
  and Docker `provider.rs` persist setup/retry state, verify channel and owner
  access, replace unavailable archives, repair both client and host SSH keys,
  and retain old credentials while referenced. Hub ownership is explicitly
  released when the owning runtime drops.
- Radio `contract.rs`, `controller.rs`, `storage_compat.rs` and `lib.rs` publish
  provider v5 and preserve v3/v4 retained authority and Hub v1/v2 state. The two
  additional synthetic fixtures, `provider-v4.json` and `hub-v2.json`, were
  captured with unmodified `e22efe82fbf464542938d52d6741d477ec5cf7ae` writers.
- Directly amended configuration, host-control and Radio requirements/designs,
  interface schemas, threat/test intent, and WP-021 spec/plan/tasks are tracked
  at their canonical paths. Supporting archive bytes and enforcement are unchanged.

Validation and concise evidence:

- `cargo fmt --all -- --check` and
  `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  passed.
- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  **1,036 passed, zero failed, 15 explicitly ignored**. Radio contributes 459
  passing tests. Loopback HTTP cases exercise actual Slack request/response
  handling for lost create replies, name collisions, archived/unavailable
  destinations, rejected bot unarchive, invitation retries and owner membership.
  Hub restart, retained metadata/Settings expiry and route changes, the native
  repair journal, actual OpenSSH key recovery, host-pin replacement and deferred
  credential retirement are covered. Closed private-controller requests reject
  credential and target fields; full native controller reuse remains a live cell.
- `cargo test --locked -p spacesuit-radio --lib pinned_upstream_command_source_matches_reviewed_table -- --ignored`:
  passed separately: **1,037 total passing tests**, with 14 external/native fixture
  cells still ignored.
- The trusted bootstrap invocation above passed before each bounded production
  amendment and for the final staged implementation against the unchanged base,
  with validator exit 0 and enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
  The final staged receipt used head `e22efe82fbf464542938d52d6741d477ec5cf7ae`;
  the committed-head check is repeated before publishing the updated PR.
- Clean-checkout restoration from the staged implementation reproduced **662**
  supporting archive members byte-for-byte with original modes, preserved **16**
  tracked canonical overrides, and refused repeated extraction. The disposable
  checkout was removed.
- `docker build --platform linux/amd64 --progress plain -f images/radio-hub/Dockerfile -t spacesuit-radio-hub:pr86-automatic-20260911 .`:
  passed. Candidate ID: `sha256:f8a237fe7c842df0839207659ee59347a3a7da170eb9bee1c3c74208ff9de6d2`.
- `docker run --rm --network none --read-only --cap-drop ALL --security-opt no-new-privileges spacesuit-radio-hub:pr86-automatic-20260911 --help`:
  passed as `10001:10001` under `tini`. This verifies packaging, not a live Slack
  or environment session. The prior task candidate was retired; installed
  services were not replaced.

Remaining qualification: an authorized live Slack workspace was not supplied in
this development environment. Full Slack Web/iPhone and native cached-controller
launch journeys, physical macOS/Windows, remaining architectures and disruptive
fault/recovery cells remain separate. Deliberate later installation must follow
the plan's protected snapshot and quiescence procedure. G8R/G10/G9 stay open.

## Controller connection isolation (2026-09-17)

The latest native Windows launch reached environment Ready and Radio Ready,
but remote lifecycle returned `OPS_BACKEND_FAILURE`. The Controller used one
service mutex for recovery, Docker inspection and request processing. Admin
requests returned unavailable on `try_lock` contention; health blocked on the
same lock. Its acceptors also performed frame I/O inline. An exact retained
import failed with unavailable and later succeeded unchanged. Five of twelve
read-only quota probes failed on contention; their handler does no Docker work.
This identifies the reproduced defect without claiming a stack trace of the
original native failure.

T012 replaces that mutex with one state owner and a bounded request queue.
The two existing acceptors dispatch bounded connection handlers; health and
quota read committed data independently. Registration acknowledges its real
result after publication. A connection-owned Fresh wait lease masks stale
availability after disconnect/expiry even while the owner is blocked. Existing
protocols, durable stores, fences and CLI retry constants remain unchanged.
The new private server module has 553 production lines replacing approximately
370; six focused tests cover blocked work/partial frames, completion, lease
loss, second-wait rejection, capacity, invalid frames and owner loss.

Validation and deployment evidence:

- Trusted full canonical validation passed before implementation, against
  base `47c11371e0a3f6e91d8a1f723a290c3b034ee419` and the unchanged enforcement
  root recorded above. Repeat the committed-head check before publishing.
- `cargo fmt --all -- --check` and
  `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  passed. `cargo test --locked --workspace --all-targets --all-features --quiet`
  passed **1,067 tests**, with **15 existing ignored tests**.
- The normal Runtime Controller Dockerfile built
  `spacesuit-runtime-controller:pr86-connections-20260917`, image ID
  `sha256:4e56deb4e746a4703f67c3cc1f90256d97a9dea853da185b7e9d52fd6b56365c`.
- A disposable container probe copied the original consistent Controller
  backup and held a Docker subprocess on a FIFO, without an engine socket.
  The prior image returned quota unavailable and blocked health beyond two
  seconds. The candidate returned quota/health in 121/128 ms including Docker
  exec overhead, held registration pending, then committed it after release.
  Both probe containers and copied volumes were removed. The final rebuild
  retained the identical executable and runtime platform manifest; only its
  build attestation changed the selected image index identity.
- Stopped the sole Controller writer, retained an additional labelled state
  backup, and replaced only the Controller through the existing Compose
  service with the same Windows target, privileges, isolation and volumes.
  The original three backups remain intact. The installed candidate is healthy;
  its Windows configured-image record now selects this candidate.
- Against the real mounted engine, **12 exact retained imports**, **12 health
  requests** and **12 quota requests** all succeeded concurrently. Health took
  133–149 ms, quota 143–175 ms and imports 870–1,057 ms, including Docker exec
  overhead. All three retained profiles/environments and backend realizations
  remained unchanged; the selected profile/environment/process generations
  stayed 27/8/15. These probes used the current exact import and did not finish
  native or Hub registration bookkeeping on the host's behalf.

The remaining PR #86 merge condition is the corrected native Windows first
and repeated launch through the pinned `.git/pr86-native-verify.ps1`, including
environment, Radio and remote-lifecycle Ready with the same environment
generation. Linux/container evidence does not substitute for that result.
No new Slack messages were sent. Broader release qualification remains open.

## One runtime authority and independent clients (2026-09-17)

The repeated native failure had a specific cause: the Controller retained
revision 27, the Hub retained 26, and native launch reused 27 for a changed
realization. Both native previous/pending records then held 27 with different
digests. Plan fingerprints include fresh observation timestamps, so a changed
realization does not necessarily mean changed compute. This was separate from
the connection-isolation issue above. The owner approved replacing that
synchronization design; the unpublished counter patch was discarded.

The completed T013 correction changes fifteen existing production files:

- Native launch/runtime/radio and operation cleanup discover the exact running
  app-server directly and treat cached profile records as historical hints.
  Client connection setup precedes optional runtime-management reconciliation.
  A verified current Hub route can advance a stale local environment-generation
  cache without restarting its discovered process. The native network-controller
  private contract advances to 1.6 so normal launch replaces an older resident
  still using the removed Hub profile API through its existing managed upgrade
  path. The app-server client protocol is unchanged.
- The Docker provider and Controller admin/state owner accept exact owned facts
  through private `ReconcileEnvironment` and `ReleaseEnvironment` actions.
  Callers supply no profile revision. Exact repeats reuse the committed result;
  changed observations receive the next internal revision. An interrupted
  backend-first write finishes its original validated core record before new
  input is processed. Fresh still completes its original claim.
- The existing core store retains one retirement high-water mark, preventing
  release/reimport from making an old mutation fence valid again. There is no
  per-environment tombstone registry. Historical state defaults the missing
  field to zero and considers its retained inventory; exhaustion fails closed.
- Hub runtime/state/compatibility remove the duplicate profile registry and its
  admin surface. New lifecycle work uses a fresh Controller capability and
  freezes the exact request. Recovery retains original requests, idempotency
  keys, uncertain outcomes and receipts even after inventory changes.
  Migration validates then removes only the v3 profile map and writes v4;
  all remaining retained work, credentials and metadata survive unchanged.

The direct amendments are ADR-022, ARC-SYS-0001, the runtime Controller IFC and
requirement/specification/testcase, the Radio lifecycle requirement and Mission
Control specification, and this package's specification/plan/tasks/handoff.
Public runtime v3, provider v5 and session contracts are unchanged. No new
service, process, dependency, database, polling or retry loop is introduced.
Ownership, quiescence, network admission and stale-target checks still govern
actual lifecycle mutations.

Validation performed:

- Trusted full canonical validation passed before implementation against base
  `47c11371e0a3f6e91d8a1f723a290c3b034ee419`, using the unchanged enforcement root
  above. Publication requires the same bootstrap against the final committed
  head; the PR records that exact head and result.
- `cargo fmt --all -- --check` and
  `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  passed. `cargo test --locked --workspace --all-targets --all-features --quiet`
  passed **1,063 tests**, with 16 opt-in tests ignored by that command.
- `cargo test --locked -p spacesuit-radio --lib pinned_upstream_command_source_matches_reviewed_table -- --ignored`
  passed separately against the pinned upstream source.
- The opt-in provider test
  `provider::tests::mounted_engine_discovers_the_existing_process_without_runtime_registration`
  passed in a task-owned container with the engine socket and an exact owned
  fixture. Two independent provider instances discovered the same PID/socket/
  process generation, initialized the app-server API and completed `thread/list`.
  Crossed instance, runtime and ownership inputs were rejected; final discovery
  returned the unchanged process. No task was started, interrupted or modified.
- Regression tests cover lost replies, stale/ambiguous native caches, changed
  public SSH keys without compute replacement, interrupted import/release,
  revision reuse prevention, foreign ownership, quota and pending Fresh,
  original receipt replay, and Hub migration/recovery across queued,
  dispatched, uncertain and terminal jobs.
- Production Controller and Hub Dockerfiles built matched Linux/amd64
  candidates, with their immutable image identities pinned in the native
  verifier. Against isolated copies of the actual failed retained state,
  Controller reconciliation produced revisions **28, 28, 29, 29**. The changed
  observation after a simulated backend-first interruption recovered correctly.
  Other inventories, Fresh claims, receipts and running identities were preserved.
  Production Hub `admin-once` migrated the actual v3 metadata and reopened v4;
  an exact JSON comparison proved that only version and profile-map removal
  changed. The running installation's original state remained unchanged.
- Full testing exposed a separate initial-state lock race: closing a lock file
  while a concurrently spawned child still holds an inherited descriptor can
  leave its lock alive. The empty-read path now explicitly unlocks, matching
  the existing successful-read path. A deterministic fork/lock probe reproduced
  close-only failure and explicit-unlock success; subsequent workspace checks
  passed. No delay or retry was added.
- After the private native contract upgrade, formatting, Clippy and the complete
  CLI test targets passed again (142 tests, two opt-in tests ignored). The
  Windows cross-target compilation
  attempt is unproved because this Linux environment lacks the MinGW C compiler;
  native compilation and execution remain part of the pinned Windows verifier.

At the end of the 2026-09-17 continuation, candidate images were prepared, not
installed. The Windows `.git/pr86-native-verify.ps1` was updated to the published source and
matched images, takes a new protected backup, and uses normal product commands
for installation. It checks first/repeated environment, Radio and lifecycle
Ready, plus unchanged environment and app-server identities/generations. The
script builds an isolated candidate CLI; it does not replace the global CLI.

**PR #86 remains draft and unmerged until that native Windows first/repeated
launch succeeds.** The current container has the engine socket but cannot
execute Windows host binaries; mounted-engine/API/migration checks do not prove
that complete native journey. Broader release qualification remains open.
No Slack message was sent and no user environment was restarted or deleted.

## Native installation lock investigation (2026-09-18)

The owner's run of product revision `1d2bcc612582276bf54654bbecc0a8fdb77ab931`
passed the native Windows MSVC release build and configuration validation. It
completed new protected backups and installed the matched candidate Hub. The
next command, `radio remote-lifecycle enable`, failed with
`OPS_INVALID_REQUEST: environment state is being changed by another operation`.
Neither first nor repeated launch ran in that attempt. Native compilation was
proved then; the later successful launch observation is recorded below.

The error is emitted by `OperationsStore` on a failed nonblocking file-lock
acquisition. This command takes `environment-set.lock` before selecting the
Docker target or entering Controller setup; its image selection remained the
previous image. Rebuilding the exact source on Linux and holding that lock in
a separate process reproduced the exact error and exit 2 with no Docker call.
Releasing the lock let the same command reach Docker. The guard already
explicitly unlocks on drop. Ordinary native SSH endpoint verification and
native lifecycle operations use the same lock, but this historical log does
not identify the competing Windows process. Do not label it a stale
registration, leaked lock, SSH process or Controller-loop failure without
further evidence, and do not add speculative retries.

The old verifier also had a confirmed cleanup defect: after stopping services
for backup it restored them only if the copy failed. Thus the later CLI error
left the prior Controller stopped. Its retained state had no pending operation
or Fresh claim, and its old format remained readable by the original image.
Starting that exact retained Controller restored healthy service without
restarting either project environment. The candidate Hub remains healthy;
the original protected backup volumes remain untouched.

The verifier is now reviewable in
`tests/platform/windows/pr86-native-verify.ps1`. Its backup scope restores only
the exact container IDs that were running before backup on success or failure,
including a partial stop. It reports restoration failures and attempts the
other restorations. A subsequent CLI lock rejection therefore leaves these
services running. Installation failures have separate Hub/Controller phase
labels. Existing complete backups are
reused without a stop or copy. It still pins the unchanged product source and
matched images; no product retry, delay, lock bypass or lifecycle change is
included in this investigation.

`-Diagnose` queries only the existing native state lock and bounded current
file-user metadata using Windows Restart Manager. It reports PID, process name,
start time and an allowlisted Spacesuit operation name, never raw command
arguments, selectors or credentials. It does not build, install, stop, restart
or terminate anything. A current file-user observation is not proof of the
historical lock holder; an unavailable query or an empty result stays explicit.
The failed-verification receipt also includes a current lock observation.

The accompanying PowerShell tests pass ten scenarios in the isolated Linux
PowerShell container: success, partial stop, copy failure, restoration failure,
Controller installation failure, an originally stopped service, reuse of
completed backups, rejection of replaced app-server identity, diagnostic-only
execution, and diagnostic initialization failure before external effects.
The C# interop declaration compiles there, but the native Windows
lock fixture is explicitly skipped. Running this test script under Windows
PowerShell 5.1 or PowerShell 7 also exercises that isolated native fixture;
that native diagnostic test has not yet run. These tooling checks do not prove
the owner's native launch or identify their competing operation.

The owner's first diagnostic at 03:59 UTC found the lock available, so it was
not permanently held. The separate file-user query failed during compilation:
Windows PowerShell's .NET Framework contains both the obsolete InteropServices
`FILETIME` and the ComTypes `FILETIME`. Compiling the query against the actual
host Framework assemblies reproduced CS0104; an explicit ComTypes alias then
compiled successfully against those same assemblies, and the nine PowerShell
scenarios still passed. Query errors now retain their error identifier/type
and any native Win32 code instead of an ambiguous truncated HRESULT. This
corrects diagnostic tooling only and does not identify the historical holder.

At 15:33 UTC the corrected diagnostic completed on the owner's Windows host:
the lock was available, `fileUsersObserved` was true and `openProcesses` was
empty. This proves the current query executes; it does not identify the
historical holder or exercise the held-lock fixture. The verifier now
initializes that query before any external command, so a failure observation
does not first wait for C# compilation. A focused additional scenario proves
initialization failure stops in preflight without any external effects.

### Native Windows launch passed (2026-09-18)

The owner ran the instrumented verifier with the project root supplied:
`& '<project>\.git\pr86-native-verify.ps1' -ProjectPath '<project>'`.
It reused the existing source build cache and completed protected backups,
installed the candidate Controller, and passed both launch checks against
unchanged product revision `1d2bcc612582276bf54654bbecc0a8fdb77ab931`:

- First and repeated launch: environment, Radio and remote lifecycle Ready.
- Repeated launch: same environment ID/generation and app-server
  instance ID/process generation as the first launch.
- Hub image: `sha256:d4a184d19578e4132229a474ccbdad8f5d54185b3e49af761f8e25c3771776c5`.
- Controller image: `sha256:385618ccb5c2455ad13c5b72628eb623f4827521a679d0f577a8f7a1b26076b2`.

The saved native receipt was read independently through the mounted engine.
Live inspection confirmed both services healthy on those exact images and
both existing project containers still running with their prior container IDs.
The isolated verifier does not replace the globally installed Windows CLI.

This passes T013's native first/repeated-launch cell. It does not identify the
historical competing Windows process: this run needed no failure observation,
and no product lock change was made. The bounded query can observe only current
file users, so neither this success nor the earlier empty query establishes
that the original contention has been corrected. No additional idle diagnostic
or blind repeat run can supply the missing historical evidence. Broader release
qualification and the isolated native held-lock diagnostic fixture remain
unproved.

### Merge-readiness review (2026-09-18)

The implementation checks and required Windows first/repeated-launch check
have passed, and current `origin/main` remains the included `47c1137` baseline.
Source comparison confirms that the Radio installation-lock wrapper and the
complete `OperationsStore` implementation match that baseline. The lock
mechanism therefore predates this PR; the cause of the particular overlap
remains unknown and could still involve changed behavior.

The earlier draft hold required identification of a historical process that
the available observations did not capture. That investigation remains open
in [issue #93](https://github.com/littleware/spacesuit/issues/93), with a bounded
reproduction, evidence and correction plan; it is not an additional failed
native-launch check. PR #86 is ready for merge on its passed implementation
and native acceptance, without claiming that the contention is fixed or
accepting the broader release gates. The global native CLI upgrade remains
separate from the isolated candidate verification.

This repository uses squash merges and deletes merged branches. The verifier
fetches the retained `refs/pull/86/head` reference so that branch deletion does
not break source acquisition; its exact product revision and image pins remain
unchanged. The real Git fetch and the ten existing PowerShell scenarios pass.
