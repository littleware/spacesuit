**WP-021 is Spacesuit’s multi-project control layer:** the Radio Hub, connections to each environment, optional lifecycle controller, and Slack Mission Control. Most user-facing features are implemented.

The specific unfinished coding work is **completing the interface between Radio and Slack**. I verified a concrete gap: the specification defines version 4, while [the implementation still uses version 3]([historical revision]#L8) and builds Slack-specific assumptions into shared identities and capabilities.

The intended flow is straightforward: Slack translates your input into a common action; Radio authenticates it and selects the exact project/environment/task; Slack renders the resulting response.

We can do the following while you direct development through iPhone Remote:

| Work | Concrete outcome |
|---|---|
| **Map the remaining differences** | A bounded implementation plan covering identities, capabilities, actions, responses, and saved-state changes. |
| **Complete the common interface** | Shared Radio types match the existing v4 contract, with Slack-specific details contained in its adapter. |
| **Update Slack integration** | Existing messages, settings, questions, approvals, and lifecycle controls use that interface consistently. |
| **Preserve existing state during upgrade** | Registrations, queued work, delivery tracking, and duplicate detection survive the transition. |
| **Test and prepare a PR** | Automated tests cover wrong targets, stale controls, duplicate events, interrupted delivery, and recovery; builds and required checks pass. |

**Your role can be entirely remote:** direct the work, resolve product choices, inspect changes, and review the PR. Compilation and automated tests run in the Spacesuit development environment.

For today, I recommend targeting **a tested PR while keeping the installed environment carrying your phone session running**. Physical-platform qualification, disruptive live failure tests, and final gate acceptance can remain deferred.

The first step is the interface/state-transition assessment—the [existing plan explicitly requires preserving job identities and history watermarks](https://github.com/littleware/spacesuit/blob/codex/wp-021-provider-interface-handoff/spec/work-packages/021-multi-project-mission-control/plan.md#L172). That will establish the actual change size before implementation.

---

## Container continuation

The text above is the owner's requested draft-PR work description, copied from
the discussion with only local links changed to repository links. This draft
publishes the previously local context so a Spacesuit container can continue
the work. It contains no provider-interface implementation.

Source baseline: `ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd` (merged PR #85).
The recent fixes through PR #85 are merged. Dated earlier report sections are
historical; their references to an open PR or a then-unfinished Fresh/Delete
increment do not supersede later recorded results. Provider v4 completion,
the integrated lifecycle qualification, and aggregate G8R/G10/G9 acceptance
remain open.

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
Primary files already tracked by this draft are omitted from the archive;
restoration adds only the previously local supporting inputs.

### Restore once in a clean checkout of this PR

Run from the repository root in the Spacesuit container. Inspect any existing
local specification/tooling files first; the extraction command refuses to
overwrite an existing file. Do not restore an older snapshot over subsequent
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

tar --keep-old-files -xzf \
  spec/work-packages/021-multi-project-mission-control/handoff-context.tar.gz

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

### First implementation checkpoint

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

### Handoff validation

Archive members were checked byte-for-byte against their local sources.
The archive and primary documents cover the complete nongenerated canonical
context and pinned tool inputs; member paths are relative regular files and
contain no links. The targeted credential-pattern scan found no matches.

The first full check exposed two task sections stored out of order in the
previously local WP-021 list. This handoff orders T001 through T010 and
preserves each task's text, identifier, and dependencies.

This handoff has no runtime code changes. Run the trusted validation command
above after restoration and again for the implementation; native provider and
physical-platform qualification remain open as recorded in the package reports.
