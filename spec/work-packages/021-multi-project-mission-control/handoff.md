**PR 86 completes the provider v4 implementation for WP-021.** The shared
contract now separates provider identity from transport, preserves signed
interaction provenance, and covers existing work and owner workflows. Slack
renders shared transient view records and receives provider coordinates without
local execution authority.

A private compatibility codec reads the exact historical metadata and v3 spool
records, then writes current metadata. Existing job/delivery IDs, deduplication,
watermarks, pending replies, attachment targets and Settings authority survive
upgrade. New task IDs and progress signatures retain their original domains.

The installed environment carrying the owner's phone session remains running.
This PR prepares a tested candidate for deliberate later installation; physical
macOS/Windows qualification, disruptive native fault tests and aggregate
G8R/G10/G9 acceptance remain separate.

## Container continuation

The initial handoff supplied canonical context only. Its implementation baseline
is `6f40869c5e3c6d2b82b1dbbf99b399360c6fbca9`, following merged PR #85 at
`ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd`. The 2026-09-10 continuation implements
the bounded review decisions in the current plan. Historical dated report
sections do not supersede this continuation or establish native gate acceptance.

### Read these documents first

- [Specification storage and lifecycle](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/README.md)
- [Work-package registry and accepted entry conditions](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/README.md)
- [WP-021 specification](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/spec.md), [plan](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/plan.md), and [tasks](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/tasks.md)
- [Provider v4 interface](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/system/interfaces/radio/IFC-RADIO-PROVIDER-001.md) and [machine-readable schema](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/system/interfaces/radio/schema.json)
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
