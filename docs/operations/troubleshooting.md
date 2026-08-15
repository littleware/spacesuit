# Troubleshooting

Start with the narrowest read-only evidence:

1. `spacesuit doctor inspect` for native host, runtime, architecture, path,
   Codex, projection, and external-target prerequisites.
2. `spacesuit status` for the selected environment and exact compatibility
   verdict.
3. `spacesuit policy` for requested, effective, realized, verified, suppressed,
   and residual authority.
4. `spacesuit radio status` for the optional connector, binding, queue, driver,
   provider, and reconciliation path.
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

A missing official artifact, integrity failure, mismatched native/harness
architecture, incompatible exact release, or unavailable compatibility
evidence prevents launch. Spacesuit never starts the harness on the host or
uses a private application-protocol fallback.

For `codex.version: latest`, a transient discovery outage may use only the last
previously verified exact pair when no newer release is known, with a prominent
stale warning. A known newer incompatible or unverified release blocks
`latest`; it is not silently replaced by an older cache entry.

For an interrupted TUI, distinguish native client exit, authenticated
transport loss, harness exit, environment stop, and enforcement loss. Ordinary
reconnect resumes the same compatible session. Enforcement loss intentionally
disconnects Codex and keeps reconnect closed until unchanged-plan verification
passes.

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

## Engines, registries, and Kubernetes targets

For host-engine access, compare the configured endpoint kind and target with
the endpoint actually exposed. For a private engine, inspect the requested and
observed rootless/rootful mode, storage driver, snapshotter, privilege needs,
network, durability, and every governed workload origin. Spacesuit does not
substitute another engine mode or security context.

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
  environment identity, plan fingerprint, and fenced writer lease;
- SDK-driver compatibility and selected environment health; and
- queue/spool limits, pending attachments/results, provider rate limits,
  history watermark, retention gap, and last reconciliation.

The required app-level scope set is exactly `connections:write`. The bot scope
set is exactly `groups:history`, `app_mentions:read`, `chat:write`,
`files:read`, and `files:write`; no user-token scope is requested. Missing,
additional, or unprovable scopes make Radio unauthorized.

Radio uses only host-initiated outbound TLS. Do not add a webhook, public
listener, port forward, VPN, or Spacesuit relay. When the host is asleep or
offline, it cannot compute; later catch-up is limited to unambiguous retained
provider history. A retention gap is reported and ambiguous messages are not
dispatched.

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
