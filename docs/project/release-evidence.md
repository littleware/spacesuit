# Release evidence

Every public Spacesuit claim is backed by a traceable behavior, interface,
automated test, real-platform result, and documentation statement. If evidence
does not support a capability on a particular combination, that combination is
rejected rather than silently offered with weaker behavior.

## Compatibility evidence

Each release records exact native host, architecture, local runtime, Codex
client and harness, environment image, configuration and state schema,
external target, API, CNI, and resolved-plan identities. Boundary versions are
tested on real hardware and real targets.

The matrix covers installation, normal operation, failures, update, rollback,
and uninstall, not merely environment creation.

## Functional evidence

End-to-end journeys cover initialization, planning, interactive open, detach,
resume, headless work, arbitrary commands, concurrent revisions, pools,
workspace preservation, services, engines, registries, external targets,
checkpoint, export, recovery, reset, removal, and garbage collection.

Radio journeys cover workspace-local Slack app setup, exact scope validation,
local pairing, binding, ordinary turns, queued follow-ups, status, steer,
interrupt, named-job cancellation, inbound and selected outbound attachments,
notifications, reconnect, retention gaps, provider rate limits, revocation,
host restart, and local panic on native macOS and Windows hosts.

Machine contracts have golden request/result, JSON, JSONL, stdout/stderr, exit,
unknown-field, and compatibility tests. Configuration has schema, semantic,
hierarchy, collision, path, selector, plan-diff, and redaction tests.

## Security evidence

No denial is claimed until a negative test proves the denied behavior fails
from every applicable workload origin. Coverage includes host paths,
credentials, engine endpoints, devices, privilege, ingress, direct and proxy
egress bypasses, metadata routes, sharing, cross-revision state, external
target identity, RBAC, and cleanup ownership.

Failure injection removes or corrupts enforcement controls while work is
active and verifies admission closure, Codex disconnection, per-origin
containment reporting, durable-state preservation, and complete recovery
verification.

Radio security evidence proves that Slack credentials, private URLs, raw
provider identities, and connector IPC do not enter the environment; Slack
messages cannot alter outer policy or lifecycle; unauthorized users, channels,
threads, edits, reactions, replays, malformed controls, unsafe files, and
model-authored Slack markup are rejected or rendered inert.

Secret scans cover source, fixtures, arguments, process metadata, logs, images,
layers, build cache, provenance, machine output, diagnostics, archives, and
exports. Redaction tests use high- and low-entropy sentinels so a hash cannot
stand in for safe removal.

## Reliability evidence

Crash points exist before and after every provider mutation. Tests exercise
lost acknowledgements, stale locks and leases, duplicated operations, partial
receipts, provider timeouts, runtime restarts, host restarts, network loss,
storage pressure, dirty workspaces, ownership mismatches, and interrupted
migrations.

Repeated recovery must converge without duplicating external effects or losing
acknowledged durable data. Cleanup race tests verify that a candidate changed
after preview is retained.

## Performance and sustained use

Measurements include plan compilation, warm attach, local cold start, status,
headless event throughput, controller-added transport latency, concurrent
allocation, pool lease/reset, log rotation, and large-state inspection.

Sustained-use tests cover log and cache bounds, repeated start/stop, many
revisions, port churn, runtime restart, credential refresh, pool quarantine,
Radio reconnect and queue pressure, and garbage collection without
durable-resource growth or cross-project collisions.

## Supply chain and packaging

Release artifacts include signed checksums, immutable image digests, software
bills of materials, build provenance, license notices, vulnerability results,
and secret-scan results. Packaging is tested from a clean macOS arm64 host,
macOS amd64 host, and native Windows x64 host with the documented runtimes.

Update tests verify staging, signature and compatibility failure, atomic
activation, migration interruption, rollback limits, and preservation of the
previous working artifact where promised.

## Documentation evidence

Every local link, example, command, configuration fragment, SVG, alt text,
platform claim, and limitation is validated. Documentation is scanned for
private authoring inputs, unshipped files, external asset dependencies,
credentials, and unsupported status claims. Visual assets have recorded
clean-room provenance and small-size rendering checks.

See [platform matrix](../reference/platform-matrix.md),
[security model](../security/model.md), and [contributing](contributing.md).
