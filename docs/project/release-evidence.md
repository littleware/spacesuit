# Release evidence

Every public Spacesuit claim is backed by a traceable behavior, interface,
automated test, real-platform result, and documentation statement. If evidence
does not support a capability on a particular combination, that combination is
rejected rather than silently offered with weaker behavior.

## Compatibility evidence

Each release records exact native host, architecture, local runtime, Codex
client and app-server, public app-server contract, environment image,
configuration and state schema, external target, API, CNI, and resolved-plan
identities. Boundary versions are tested on real hardware and real targets.

The matrix covers installation, normal operation, failures, update, rollback,
and uninstall, not merely environment creation.

## Functional evidence

End-to-end journeys cover initialization, planning, interactive open, detach,
resume, headless work, arbitrary commands, independent concurrent revisions,
workspace preservation, services, engines, external targets, export, recovery,
reset, removal, and garbage collection.

Radio journeys cover workspace-local Slack app setup, exact scope validation,
local pairing, binding, ordinary turns, queued follow-ups, status, steer,
interrupt, final-response follow-up, named-job cancellation, inbound and
selected outbound attachments, notifications, reconnect, retention gaps,
provider rate limits, revocation, host restart, and local panic on native
macOS and Windows hosts.

Native inner-approval evidence is required for every production tuple and
covers controller-authored signed Block Kit actions, exact binding to the owner,
thread, turn, request, expiry, generation, and frozen plan, single-use and stale
or replayed action rejection, and proof that ordinary text cannot approve or
expand authority. Experimental `requestUserInput` has signed-modal G1R fixtures
when advertised and a visible unsupported outcome otherwise.

Radio-only journeys prove direct native-Rust app-server control through standard
input and output over backend exec/attach with no app-server listener. Remote
journeys prove a controller-owned authenticated backend raw tunnel exposes the
WebSocket only on host loopback, with no container port publication or general
forwarding path. Cross-surface journeys prove both handoff directions on the
same canonical app-server thread, one serialized active controller, quiescent
handoff with no active turn or pending app-server request, stale-generation
rejection, and independent transport recovery without prompt replay or
duplicate work.

Machine contracts have golden request/result, JSON, JSONL, stdout/stderr, exit,
unknown-field, and compatibility tests. Configuration has schema, semantic,
hierarchy, collision, path, selector, plan-diff, and redaction tests.

## Security evidence

No denial is claimed until a negative test proves the denied behavior fails
from every applicable workload origin. Coverage includes host paths,
credentials, engine endpoints, devices, privilege, ingress, direct and proxy
egress bypasses, metadata routes, sharing, cross-revision state, external
target identity, RBAC, and cleanup ownership.

Engine evidence distinguishes unrestricted raw access from denial. Raw access
voids a verified policy-containment verdict. Mediated host-engine requests prove
only typed rejection before mutation or credential release in this product cut.
GPU evidence distinguishes an unsupported runtime from an exact Windows Docker
Desktop NVIDIA request and verifies the observed Docker device request. Managed
registries are not a Spacesuit capability.

Restricted local cells prove one persistent primary environment container and
no persistent controller, firewall, DNS, gateway, or engine mediation sidecar
container. Evidence records the pinned short-lived setup helper, closed initial
admission, installed namespace-scoped IPv4/IPv6/DNS/ingress/egress/anti-spoof
policy, independent inspection and probes, helper exit and removal, dropped
handles, and workload denial of every policy-administration path. It also
proves hostname routing through native host policy DNS and the pass-through
gateway, direct packets only for explicit IP/CIDR grants, restart closure, and
required-cell failure when any fact is unprovable.

Failure injection removes or corrupts enforcement controls while work is
active and verifies admission closure, Codex disconnection, per-origin
containment reporting, durable-state preservation, and complete recovery
verification.

Radio security evidence proves that Slack credentials, private URLs, raw
provider identities, and connector IPC do not enter the environment; Slack
messages cannot alter outer policy or lifecycle; unauthorized users, channels,
threads, edits, reactions, replays, malformed controls, unsafe files, and
model-authored Slack markup are rejected or rendered inert.

Radio storage evidence proves the app-server thread remains canonical
conversation state, the local journal remains canonical accepted-command and
delivery state, and Slack remains a provider projection. Retention, edits,
deletions, reconnect gaps, and provider loss cannot rewrite local accepted work
or trigger history-based session reconstruction.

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
headless event throughput, app-server standard-input/output and optional
loopback-WebSocket controller-added latency, handoff latency, concurrent
environment allocation, log rotation, and large-state inspection.

Sustained-use tests cover log and cache bounds, repeated start/stop, many
revisions, port churn, runtime restart, credential refresh, Radio reconnect
and queue pressure, and garbage collection without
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
