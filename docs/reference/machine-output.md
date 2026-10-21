# Machine output

Spacesuit machine output is a typed interface, not terminal prose to scrape.
This page documents host-control contract `1.0.0`, machine envelope
`spacesuit.machine/v1`, and headless Codex event envelope
`spacesuit.codex-event/v1`.

## Selecting output

```text
spacesuit status --format json
spacesuit logs --format jsonl
```

| Mode | stdout | stderr |
| --- | --- | --- |
| Human | Terminal-oriented result | Progress, warnings, diagnostics |
| JSON | One versioned final result or typed error | Progress and diagnostics |
| JSONL | Ordered versioned envelopes | Diagnostics not selected as events |
| Headless Codex | Caller-selected official events/final output in Codex event envelopes | Environment lifecycle and controller diagnostics |

Machine stdout contains payload only. It never contains color, spinners,
prompts, or advisory prose. JSON and JSONL force color off; `NO_COLOR` and
`--no-color` affect human rendering only.

## Host-control envelope

`launch --format json` can return `state: "workspace-ready"` and
`services: "pending"` in normal mode. This result contains `kind: "launch"`,
`environmentInstance`, `environmentId`, `environmentGeneration`, the original
opaque `launchId`, and the declared `desktopSshHost`. It omits app-server identity,
Codex release and verified client-service status. The Controller continues the
original operation after the CLI exits. Use `launch --wait-ready --format json`
for the full-ready result, and ordinary `status` for current progress or failure.
Strong mode always retains full-ready completion. An earlier workspace result
does not certify later client-service success.

Every host-control machine record has exactly three fields:

```json
{
  "schema": "spacesuit.machine/v1",
  "operationId": "op_01JEXAMPLE",
  "payload": {
    "kind": "progress",
    "progress": {
      "operationId": "op_01JEXAMPLE",
      "sequence": 4,
      "timestamp": "2026-08-15T18:04:31Z",
      "phase": "environment-start",
      "state": "running",
      "message": "Waiting for required services"
    }
  }
}
```

The example conforms to host-control contract `1.0.0`; identities are
illustrative but structurally complete. The closed payload kinds are:

| `payload.kind` | Typed body |
| --- | --- |
| `operation-outcome` | Terminal status, operation kind, times, receipts, and its operation-specific result or error. |
| `progress` | Per-operation sequence, timestamp, phase, state, and optional safe message. |
| `lifecycle` | An environment state transition bound to operation and intent identities. |
| `error` | Stable code/category, safe message, retryability, and typed safe references. |
| `resource-receipt` | Immutable provider observation and ownership proof. |
| `enforcement-state` | Healthy, degraded, quiescing, critical-uncontained, quiesced, or recovery-verification state. |

Unknown fields or payload kinds are invalid. A reader checks `schema`, the
payload discriminator, and the operation/result relationship before consuming
fields.

## JSON and JSONL

JSON emits one terminal envelope for a bounded operation. JSONL carries the
ordered progress, lifecycle, receipt, enforcement, and terminal envelopes for
streaming work. Sequences are monotonic inside their owning operation or
stream; different operations are correlated by stable IDs rather than by
wall-clock order.

A stalled or closed consumer does not create unbounded retention. Spacesuit
applies the operation's bounded backpressure and cancellation contract and
reports a typed terminal outcome. Cancellation is idempotent and cannot turn a
completed operation into replacement work.

## Version and status records

For Kubernetes, status reports that container-engine access is unavailable and
default-mode engine requests are ineffective. Human output includes this note;
JSON writes it to stderr without changing the compatibility report.

`spacesuit --version --format json` returns the closed
`spacesuit.version/v1` report: product version, build identity, source revision,
build target, and supported configuration/state/journal/machine/host-control
schema sets. It performs no project discovery or backend access.

`spacesuit status --format json` returns one
`spacesuit.environment-status/v1` report for the selected environment. Its fields
are `projectId`, `environmentId`, nullable `planFingerprint`, `recordedLifecycle`,
nullable `environmentGeneration`, nullable `current`, and nullable `lastVerification`.
`current` contains `observedAt`, boolean `computeRunning`, and nullable boolean
`appServerRunning`; unavailable or changed identity remains unknown. Historical
`lastVerification` preserves its original `verifiedAt`, `observedAt`, and admission
`observation` state/cause. It does not establish current readiness or authority.
Ordinary status requires the serving Controller, performs no lifecycle effects,
and does not refresh those historical facts.

`spacesuit status --deep --format json` returns one
`spacesuit.environment-compatibility/v1` report for the selected environment.
It identifies product/build, resolved schema versions, project/environment,
nullable plan fingerprint, nullable backend/image/Codex/session records,
evidence references, evaluation time, and one aggregate verdict:

- any incompatible required component makes the result `incompatible`;
- otherwise, any missing or unverified required plan/backend/image/Codex fact
  makes it `unverified`; and
- only complete matching compatible required facts make it `compatible`.

A null session means no session is active and does not by itself change the
aggregate verdict.

For a restricted environment, deep status also writes an `enforcement-state` envelope
to stderr. Its gates and origin proofs distinguish observation loss from verified
drift shutdown. A degraded state's last verified admission is historical; it does
not prove current health or authorize a replacement boot. Incomplete cutoff or
halt remains `critical-uncontained`, including when compute has stopped but
traffic cutoff could not be verified.

## Headless Codex events

Caller-selected official headless data uses
`spacesuit.codex-event/v1`. Each event contains `runId`, contiguous `sequence`,
`timestamp`, `kind`, and an opaque JSON `payload`. The closed kinds are
`status`, `upstream-event`, `final-output`, and `diagnostic`.

For headless output, `--format json` emits one JSON array whose elements are
versioned event envelopes; `--format jsonl` emits the same envelopes one per
line. Each mode ends with a `status` envelope, and a successful upstream turn
identifies the last native agent message with a separate `final-output`
envelope without removing or changing the original upstream event.

Spacesuit preserves supported upstream event and final-output values without
interpreting the Codex application protocol. This stdout is the caller's data
plane. Prompts, model output, tool payloads, and attachment bytes are not
copied into controller logs, metrics, traces, diagnostics, evidence, or support
archives.

Headless runs declare positive timeout, buffer, retained-byte, retention-time,
and consumer-stall limits before launch. Natural exit, cancellation, timeout,
backpressure, signal, and launch failure remain distinct typed terminations.
Kubernetes preserves the original execution's numeric exit code without inferring
a signal from it. A cancelled terminal record requires that code and confirmed
command-process exit. Missing exit confirmation reports non-retryable unknown
completion; a confirmed stop without its numeric result also fails without a
fabricated terminal event.

## Errors and exits

A machine error has a stable code; one of the closed categories
`configuration`, `prerequisite`, `policy`, `backend`, `codex`, `timeout`,
`cancellation`, `destructive-refusal`, or `internal`; a safe message;
retryability; and optional safe actions or typed references.

Secret values, provider tokens, Slack/user content, user file contents, raw
host-private paths, and generic unredacted detail maps are forbidden. A child
process exit is preserved as typed process termination and is not confused
with a controller crash.

Machine mode never waits for an interactive answer. If exact destructive
authorization or diagnostic consent is missing, the request returns a typed
refusal with zero mutation.

See [command-line reference](cli.md),
[headless use and independent environments](../guides/headless-and-pools.md), and
[doctor and diagnostics](../operations/doctor-and-diagnostics.md).
