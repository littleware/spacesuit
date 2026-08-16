# Troubleshooting

Start with the narrowest read-only evidence:

1. `spacesuit doctor inspect` for native host, runtime, architecture, path,
   Codex, projection, and external-target prerequisites.
2. `spacesuit status` for the selected environment and exact compatibility
   verdict.
3. `spacesuit policy` for requested, effective, realized, verified, suppressed,
   and residual authority.
4. `spacesuit radio status` for the optional connector, binding, queue,
   app-server transport, controller lease, provider, and reconciliation path.
5. `spacesuit logs` for bounded metadata-only lifecycle records around the
   operation.

Do not broaden authority as a generic diagnostic step. Spacesuit classifies
the failing boundary so the correction can remain exact.

## Configuration and policy

Unknown keys, duplicate mappings, invalid paths, overlapping targets, missing
host-engine decisions, contradictory declarations, suppressed dependencies,
stale observations, and unavailable enforcement fail before mutation. The
typed error identifies a safe structural or capability path and closed reason.

Fix `spacesuit.yaml` or select a backend that can realize it exactly. A CLI
flag, runtime default, provider fragment, Slack message, or agent output cannot
temporarily grant a mount, credential, route, privilege, device, engine, Radio,
or external target.

## Codex pair or transport

A missing official artifact, integrity failure, mismatched native/app-server
architecture, incompatible exact release, or unavailable compatibility
evidence prevents launch. Spacesuit never starts the app-server on the host or
uses a private-protocol fallback.

For `codex.version: latest`, a transient discovery outage may use only the last
previously verified exact pair when no newer release is known, with a prominent
stale warning. A known newer incompatible or unverified release blocks
`latest`; it is not silently replaced by an older cache entry.

For an interrupted TUI, distinguish native client exit, optional authenticated
loopback-WebSocket loss, app-server exit, environment stop, and enforcement
loss. Ordinary reconnect resumes the same compatible thread. Enforcement loss
intentionally disconnects Codex and keeps reconnect closed until unchanged-plan
verification passes.

Radio without Remote uses app-server standard input and output. If that path
fails, check backend exec/attach, the app-server process, the exact public
app-server contract, and the bound thread. Do not create a WebSocket listener
merely to repair Radio.

## Workspace and Git

Acquisition errors distinguish remote reachability, TLS or SSH host-key
verification, authentication, missing ref, commit mismatch, submodule, LFS,
and local storage failures. Confirm the configured HTTPS/SSH remote and one
optional typed ref. The host checkout is not a fallback source.

Schema 1 has no revisions list or post-creation repository refresh. If work
must begin from another ref, create a separately owned environment/workspace.
Before reset, recreate, or remove, inspect and export valuable durable work;
dirty or ambiguous state blocks unsafe automation.

## Runtime, paths, and storage

Common causes include an unavailable configured Docker context, endpoint
identity drift, an image missing the current architecture, unsupported
rootless/rootful private-engine facts, a source outside runtime sharing, a
Windows drive/UNC ambiguity, symlink or junction escape, insufficient storage,
port collision, or an unhealthy required service.

Use the exact typed projection and target path. Schema 1 has no live writable
host input, and Spacesuit will not turn an unenforceable read-only view into a
writable mount or copy.

## Authentication, contexts, and secrets

Status distinguishes unavailable source, failed stable capture, stale or
unpublished projection, manager/command-source failure, and target rejection
without exposing bytes. A prior complete authentication snapshot is preserved
when refresh input is missing or unstable; Spacesuit never publishes an empty
replacement.

For Git-backed context, check credential-free remote identity, exact ref,
resolved commit, selected paths, fail-closed drift, and explicit local-overlay
precedence independently. Imported content cannot fix failure by choosing a
host path, command, credential, overlay, or network route.

An owner-local command secret must match the accepted plan and exact
non-secret execution policy. Missing one-use consent, nonzero exit, timeout,
oversized stdout, or any unrepresentable source fails without a shell or
plaintext fallback.

## Network enforcement

A policy refusal identifies the unsupported route/publication or uncovered
workload origin. Health output identifies each origin as proven paused/stopped,
running, or explicitly unverified and names the failed inspection or negative
probe.

Do not add unrestricted egress, disable TLS verification, or suppress a probe
to make the environment ready. Repair the exact runtime control, correct the
destination, or deliberately change `spacesuit.yaml` and review the resulting
authority expansion.

The governing control must remain outside workload authority. An
environment-local firewall, resolver, proxy setting, or process that Codex can
replace cannot repair a missing outer guarantee.

For a restricted local environment, verify one persistent primary container
and no persistent controller, firewall, DNS, gateway, or engine mediation
sidecar container. Confirm that the pinned setup helper installed and inspected
the complete namespace-scoped kernel policy while admission was closed, then
dropped every handle, exited, and was removed before workload or credential
release. Confirm the environment lacks policy-administration capabilities,
namespace-entry paths, raw engine access, writable enforcement state, and
equivalent devices.

Hostname routes must traverse the healthy native host policy DNS and
pass-through gateway. Direct upstream packets are valid only for explicit IP
or CIDR grants. If a restart or recreated namespace bypasses closed admission,
or the selected provider cannot prove any required fact, keep work blocked and
classify that provider cell as unsupported.

## Engines, registries, and Kubernetes targets

For host-engine access, compare the configured endpoint kind and target with
the endpoint actually exposed. For a private engine, inspect the requested and
observed rootless/rootful mode, storage driver, snapshotter, privilege needs,
network, durability, and every governed workload origin. Spacesuit does not
substitute another engine mode or security context.

An unrestricted raw endpoint is expanded authority and voids verified policy
containment. For a mediated endpoint, also verify the closed typed native host
interface, every exposed operation, and pre-start policy admission for each
created workload. A mediated label without current inspection and negative
probes is unverified, not contained.

For external Kubernetes targets, verify exact server/cluster identity,
configured context, namespace, RBAC, route, CNI enforcement, and immutable
ownership UIDs independently. An ambient current context or matching display
name is not proof.

## Radio and Slack

Start with `spacesuit radio status`. Check, in order:

- `capabilities.radio.enabled` in the unchanged accepted environment plan;
- user-service state and outbound DNS/TCP 443 access to Slack Socket Mode and
  Web API endpoints;
- host-only app/bot credential availability and exact Slack scope equality;
- paired installation, exact owner, private non-Connect channel, bound thread,
  environment identity, plan fingerprint, fenced controller lease, and active
  controller generation;
- public app-server compatibility, backend exec/attach and
  standard-input/output state, optional Remote raw-tunnel and
  loopback-WebSocket state, and selected environment health; and
- queue/spool limits, pending attachments/results, provider rate limits,
  history watermark, retention gap, and last reconciliation.

The required app-level scope set is exactly `connections:write`. The bot scope
set is exactly `groups:history`, `app_mentions:read`, `chat:write`,
`files:read`, and `files:write`; no user-token scope is requested. Missing,
additional, or unprovable scopes make Radio unauthorized.

For a missing or rejected Slack approval or question, inspect the pinned
app-server capability disposition, current fenced server-request identity,
signed Block Kit action or modal, owner/thread/turn/expiry/generation binding,
and unchanged plan fingerprint. Native inner approval is required for a
production tuple. Experimental `requestUserInput` fails visibly as unsupported
unless its exact pinned G1R fixtures pass. Ordinary message text is always a
prompt or follow-up, never an approval.

Radio uses only host-initiated outbound TLS. Do not add a webhook, public
listener, port forward, VPN, or Spacesuit relay. When the host is asleep or
offline, it cannot compute; later catch-up is limited to unambiguous retained
provider history. A retention gap is reported and ambiguous messages are not
dispatched.

Slack history is only a provider projection. Do not use it to rebuild an
app-server thread, infer that a local command was accepted, or resolve an
uncertain Slack-to-Remote handoff. The local binding, journal, spool, app-server
thread, lease, and controller generation decide those outcomes.

If identity, plan, lease, or provider state may be compromised, run
`spacesuit radio panic` locally. It closes routes, rejects queued dispatch, and
cancels Radio-owned work where safe without changing unrelated environments.

## Interrupted operations

A partial operation is evidence to inspect, not permission to delete. Run
`spacesuit recover inspect` to compare the host journal, immutable receipts,
and fresh provider identities. Apply only an offered action whose exact
ownership, idempotency/compensation, scope, and authorization still match.
Unknown ownership remains untouched.

## Asking for help

Use `spacesuit doctor bundle-preview`, review the exact manifest, then create a
local bundle only with consent bound to that manifest. Share the minimum
redacted records. Never publish credentials, prompts, model/Slack content,
attachments, private repository data, raw provider identities, bearer URLs, or
sensitive target details.

See [doctor and diagnostics](doctor-and-diagnostics.md),
[recovery](recovery.md), and [security reporting](../security/reporting.md).
