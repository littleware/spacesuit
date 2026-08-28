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
| `spacesuit status` | Environment | What product/backend/image/Codex/session compatibility is recorded for this environment? |
| `spacesuit policy` | Project or environment | What authority was requested, effective, realized, verified, suppressed, or left as residual risk? |
| `spacesuit radio status` | Global | Is the opt-in connector, pairing, binding, queue, spool, app-server transport, controller lease, and reconciliation path healthy? |

All views have typed human and machine renderings. `status --format json`
returns one closed environment-compatibility report; unavailable facts remain
null or unverified rather than guessed.

## Doctor inspection

With no selectors, Doctor uses `.devcontainer/spacesuit.yaml` when it exists
and selects the recorded environment whose accepted configuration digest
matches that file. Use `--project` and `--environment` to inspect another
record explicitly. If no matching environment exists, environment-specific
facts remain `unverified`; Doctor does not create or alter one.

Doctor reports:

- the running Spacesuit product build and native target;
- access to the local operations-state and bounded-log stores;
- the local-only diagnostic-bundle invariant; and
- recorded backend, image, Codex-pair, and aggregate compatibility for the
  selected environment, including available typed evidence references.

Doctor does not contact Docker, Codex, a credential provider, Kubernetes, or
Slack to turn missing facts into success. Use `spacesuit policy` for a fresh
read-only Docker authority inspection, `spacesuit status` for the selected
record, and the owning launch/connect/Radio operation for its live preflight.
Unavailable facts remain `unverified` rather than being guessed.

## Environment compatibility

`spacesuit status --format json` identifies:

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
healthy. It reports redacted user-service and provider connection state,
pairing/binding health, exact bound environment availability, plan drift,
app-server backend exec/attach and standard-input/output state, optional Remote
raw-tunnel and loopback-WebSocket state, fenced controller lease and generation,
active Slack-or-Remote controller, queue/spool bounds, pending delivery counts,
native inner-approval and experimental `requestUserInput` capability
dispositions, pending server-request state, history watermark, last
reconciliation, and credential availability without values.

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

Diagnostic collection is a two-step local operation:

```text
spacesuit doctor bundle-preview
spacesuit doctor bundle-create
```

Preview returns the exact component/file manifest, exclusions, estimated size,
and destination. Creation requires consent bound to that unchanged manifest;
if it changes, Spacesuit stops and requires a new preview. Nothing uploads
automatically.

A bundle may contain redacted configuration/policy metadata, compatibility
facts, selected bounded logs, ownership receipts, safe health observations,
and safe command outcomes. It excludes credentials, prompts, model output,
Slack/user content, repository contents, attachment/result bytes, and files
outside the reviewed manifest.

Complete process-environment listings or blocks and all core files, minidumps,
crash dumps, crash reports, and debugger-memory artifacts are categorically
excluded: Spacesuit does not open or read them even after ordinary bundle
consent. Only typed, redacted process-outcome metadata may remain.

See [troubleshooting](troubleshooting.md),
[machine output](../reference/machine-output.md), and
[security reporting](../security/reporting.md).
