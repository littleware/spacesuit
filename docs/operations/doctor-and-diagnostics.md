# Doctor and diagnostics

Spacesuit separates host prerequisites, environment compatibility, effective
authority, Radio health, and diagnostic collection. Read-only diagnosis never
starts a runtime, widens a plan, or mutates resources to make the result look
healthier.

## Primary views

| Command | Scope | Answers |
| --- | --- | --- |
| `spacesuit --version` | Global | What product/build and contract-schema versions does this binary support? |
| `spacesuit doctor inspect` | Global, project, or environment | Are the local operations stores usable, and what compatibility facts are recorded for the selected environment? |
| `spacesuit status` | Environment | What lifecycle is recorded, what compute/app-server state is observable now, and when was protection last verified? |
| `spacesuit status --deep` | Environment | What product/backend/image/Codex/session compatibility and enforcement can the runtime inspect? |
| `spacesuit policy` | Project or environment | What authority was requested, effective, realized, verified, suppressed, or left as residual risk? |
| `spacesuit radio status` | Installation | Is the Hub absent, starting, unhealthy, or healthy; and, when healthy, is it enabled or panic-locked and how many bounded routes does it retain? |

All views have typed human and machine renderings. `status --format json`
returns `spacesuit.environment-status/v1`, separating current observations from
recorded lifecycle and historical verification. Use `status --deep --format
json` for the environment-compatibility report. Unavailable facts remain null
or unverified rather than guessed.

## Doctor inspection

With no selectors, Doctor uses `.devcontainer/spacesuit.yaml` when it exists
to identify the project, then selects its sole registered environment. Use
`--project PROJECT_ID` to select a recorded project and `--environment
ENVIRONMENT_ID` to select an exact environment; the latter is required when
the project has more than one registered environment. Without a selected
environment, environment-specific facts remain `unverified`. Doctor does not
create an environment.

Doctor reports:

- the running Spacesuit product build and native target;
- access to the local operations-state and bounded-log stores;
- the local-only diagnostic-bundle invariant; and
- recorded backend, image, Codex-pair, and aggregate compatibility for the
  selected environment, including available typed evidence references.

For a selected environment, Doctor uses the owning runtime's inspection path,
which can contact its Controller and Docker or Kubernetes. It does not launch
or repair workloads to obtain a successful result. Inspection failures remain
visible. Use `spacesuit policy` for the Docker authority view, `spacesuit
status` for the bounded current observation, and `spacesuit status --deep` for
full compatibility and enforcement inspection.

## Environment compatibility

`spacesuit status --deep --format json` identifies:

- product version, build ID, build target, and resolved schema versions;
- project and environment identities and nullable accepted-plan fingerprint;
- nullable backend, image, exact Codex pair, and active-session records;
- typed evidence references and per-component verdicts; and
- aggregate `compatible`, `unverified`, or `incompatible` verdict and
  evaluation time.

Any incompatible required component wins. Otherwise, a missing or unverified
required plan/backend/image/Codex fact makes the aggregate `unverified`. Only
complete matching compatible required facts yield `compatible`. A null session
means no active session and does not by itself change the aggregate.

## Policy view

`spacesuit policy` connects the authored configuration to observed reality. It
reports the plan fingerprint and redacted configuration provenance, then keeps
requested, effective, realized, verified, and residual authority separate for
each canonical capability path. Suppressed descendants and stale-grant removal
obligations remain visible.

Private identifiers and target claims are digests or typed safe references.
The report contains no secret value, generated content, Slack/user content,
provider token, or unredacted host-private path.

## Radio health

`spacesuit radio status` is available even when no environment or app-server is
healthy. It reports the Hub container lifecycle and, for a healthy Hub, its
ready/enabled/panic state plus bounded provider, project, environment, thread,
attachment, and outbox counts. It does not invent per-environment app-server or
provider-connection health that the Hub status contract does not expose.

Raw Slack workspace/app/channel/thread/user/file IDs, filenames, message or
attachment digests, prompts, responses, attachment bytes, bearer URLs, and
opaque Codex app-server thread references never enter logs, diagnostics,
telemetry, or evidence. Evidence correlation uses per-run keyed pseudonyms
whose key is not included in the bundle.

## Logs

`spacesuit logs` reads a bounded snapshot of controller and lifecycle records;
v1 does not retain a separate streaming follow service. Dropped-record
counters stay visible when writers cannot retain another eligible record.

Logs exclude prompts, app-server payloads, model output, Slack content,
credential values, user files, and raw host-private paths. Active segments
seal before 16 MiB. Closed segments retain at most seven days, with hard totals
of 256 MiB per environment and 2 GiB globally. If no eligible segment can make
room, the new record is dropped and a metadata-only loss counter increments;
durable product state is never deleted to satisfy a log limit.

## Diagnostic bundles

The diagnostic bundle interface has two local commands:

```text
spacesuit doctor bundle-preview ./spacesuit-diagnostics.tar.gz
spacesuit doctor bundle-create ./spacesuit-diagnostics.tar.gz --consent CONSENT_ID
```

Preview collects and freezes the typed diagnostic records. Creation uses those
exact bytes, including their original observation times, without inspecting the
provider again. Later environment changes do not alter the previewed snapshot.
To collect newer observations, run preview again and use its returned consent.

Only the most recent preview is retained per local user. A new successful
preview replaces it; successful creation removes it. The pending metadata is
stored in the existing operations area and capped at 64 MiB on disk, in addition
to the 64 MiB uncompressed-record bound. No archive is created before consent.
Changed records, config/project/environment selectors, destination or consent
are refused; an existing destination is never overwritten. A failed creation
retains the pending snapshot for retry. Use the same config path and selectors
for both commands; relative paths are resolved from the current directory.

Bundle preview and creation emit JSON and do not accept `--format`. Preview returns the exact
typed-record manifest, exclusions, uncompressed byte count, destination identity,
manifest digest, and `consentId`. `CONSENT_ID` denotes that returned value.
Creation requires the same destination and selection and consent bound to the
unchanged manifest. The archive format is gzip-compressed tar; nothing uploads
automatically.

Use the same optional `--config PATH`, `--project PROJECT_ID`, and
`--environment ENVIRONMENT_ID` selectors for both steps. `--config` defaults to
`.devcontainer/spacesuit.yaml`. `--project` is a recorded ID, not a checkout path;
there is no `--session` selector. When multiple registered environments are
present, select the exact environment explicitly. Typed records are bounded to
64 MiB uncompressed.

The source allowlist includes version and compatibility reports, doctor checks,
enforcement state, ownership receipts, and bounded-log summaries. It excludes
credentials, prompts, model output,
Slack/user content, repository contents, attachment/result bytes, and files
outside the reviewed manifest.

Complete process-environment listings or blocks and all core files, minidumps,
crash dumps, crash reports, and debugger-memory artifacts are categorically
excluded: Spacesuit does not open or read them even after ordinary bundle
consent. Only typed, redacted process-outcome metadata may remain.

See [troubleshooting](troubleshooting.md),
[machine output](../reference/machine-output.md), and
[security reporting](../security/reporting.md).
