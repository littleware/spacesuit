# Doctor and diagnostics

Spacesuit separates host prerequisites, environment compatibility, effective
authority, Radio health, and diagnostic collection. Read-only diagnosis never
starts a runtime, widens a plan, or mutates resources to make the result look
healthier.

## Primary views

| Command | Scope | Answers |
| --- | --- | --- |
| `spacesuit --version` | Global | What product/build and contract-schema versions does this binary support? |
| `spacesuit doctor inspect` | Global, project, or environment | Can this native host, runtime, architecture, path setup, Codex pair, and target support the request? |
| `spacesuit status` | Environment | What exact product/backend/image/Codex/session compatibility is observed now? |
| `spacesuit policy` | Project or environment | What authority was requested, effective, realized, verified, suppressed, or left as residual risk? |
| `spacesuit radio status` | Global | Is the opt-in connector, pairing, binding, queue, spool, app-server transport, controller lease, and reconciliation path healthy? |

All views have typed human and machine renderings. `status --format json`
returns one closed environment-compatibility report; unavailable facts remain
null or unverified rather than guessed.

## Doctor inspection

Doctor reports:

- native host OS/build/architecture and supported release-manifest window;
- selected Docker product, exact context, engine API, rootless/rootful facts,
  storage driver, snapshotter, file sharing, sockets or named pipes;
- one-primary-container topology, closed provider admission, pinned setup-helper
  compatibility, departed-helper and dropped-handle proof, namespace-scoped
  kernel-policy inspection, and workload denial of policy administration;
- native host policy DNS and pass-through gateway health, with hostname versus
  explicit IP/CIDR route realization;
- required Linux image architecture, digest, SBOM, provenance, and scan facts;
- official native Codex client/Linux app-server, public app-server contract,
  Radio backend exec/attach standard-input/output, and optional Remote raw
  tunnel and WebSocket compatibility;
- filesystem, drive, UNC, symlink, junction/reparse, case, permission, and
  capacity constraints;
- projection-source availability without reading or displaying secret values;
- external Kubernetes server identity, context, RBAC, CNI, route, and
  ownership prerequisites; and
- update, state, journal, and migration compatibility.

For engine authority, Doctor distinguishes explicit denial, an unrestricted
raw endpoint, and a mediated endpoint. It reports a mediated path as
containment-eligible only when a closed typed native host interface, governed
created-workload admission, inspection, and current negative probes are all
available. A raw endpoint is expanded authority and voids verified policy
containment.

Failures are specific: an unreachable Docker Desktop Linux context, mismatched
engine endpoint, unavailable image platform, stale provider observation, or
unverifiable denial is not collapsed into a generic runtime warning. Doctor
does not start an engine, switch a context, install software, access a
credential, or contact Slack unless the selected Radio status operation owns
that provider check.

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

Human status may additionally summarize environment lifecycle, services,
locks, leases, current work, enforcement state, and external-target receipts,
but it is rendered from the same typed records. Stale receipts never become
current success.

For a restricted local environment, status also proves exactly one persistent
primary environment container, zero persistent policy-control sidecars, the
departed setup helper, immutable kernel-policy identity, native host DNS and
gateway health, and closed admission after any namespace recreation. An
unprovable required provider cell is `incompatible`, not a warning.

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

`spacesuit logs` reads bounded controller and lifecycle records. Streaming uses
the separate `follow` operation and remains bounded; dropped-record counters
stay visible when a consumer cannot keep up.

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
