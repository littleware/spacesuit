---
id: TM-RADIO-001
aliases: []
type: threat-model
title: Radio Hub and remote-control threat model
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-10'
interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-RUNTIME-002]
data_assets: ['Radio health, redacted diagnostics, and security outcomes', 'provider messages, Codex questions and responses, and attachment bytes', 'Hub-only provider credentials and content key', 'project, environment, generation, app-server, Codex thread, provider attachment, Radio-writer-fence, and client reconnect observations', 'local-launch Runtime Controller environment registrations, idempotency journal, and ownership decisions', 'provider delivery IDs, logical-message IDs, watermarks, bounded spool, routes, ACLs, notifications, and outbox state']
scope: system
---

# TM-RADIO-001: Radio Hub and remote-control threat model

## Scope and assets

This model covers the explicitly enabled Radio path from provider clients
through the provider cloud to one installation-scoped Radio Hub, from the Hub
through one private authenticated session per environment to the official
Codex app-server, and from the Hub to the Runtime Controller through locally
enabled closed lifecycle requests. Default-allow creation uses saved prepared
projects and shared lifecycle without a native worker; strong mode retains
its existing native enforcement authority.

It covers immutable provider/project/environment/thread routing, multi-project
isolation, messages and controls, attachments/results, one writer fence per
thread for Radio-local dispatch, connect-at-any-time cross-client access,
Hub and environment recovery, delivery ordering/idempotency, bounded
state, notification and Mission Control projections, Controller capability,
strong-network separation, observability, and disablement.

Protected assets are:

- Hub-only provider credentials and encrypted-spool content key;
- immutable provider installation, owner, project-channel, environment,
  generation, app-server, Codex thread, and attachment identities;
- the accepted plan, locally registered Controller environment records, and
  every outer denial;
- Codex thread and command integrity, including exact turn/fence targets;
- user content, questions, responses, filenames, and file bytes;
- Hub routing, ACL, delivery, deduplication, lease, spool/outbox, and recovery
  truth;
- Controller registration, ownership, idempotency, and lifecycle truth; and
- proof that Hub, Controller, and agent environments possess only their
  intended disjoint authorities.

Trusted assumptions are the owner-controlled native launcher and local setup,
host/runtime/kernel, selected external enforcement, exact built images, Hub and
Controller binaries, and pinned official app-server within their documented
boundaries. Provider clouds are trusted for service operation but not E2EE,
local execution truth, exactly-once behavior, or Spacesuit authorization.
Repository content, provider content, attachments, model/tool output, agent
environment processes, and all cross-boundary payloads are untrusted.

Compromise of the host operating system, runtime/kernel, provider tenant
administration, or deliberately granted environment authority remains outside
the containment claim. Compromise of one Spacesuit component is not assumed
harmless: the authority separation below limits its immediate blast radius.

## Trust boundaries

Guided Remote setup (owner-approved 2026-10-01) retains the existing private
app-server route. A forged device-login URL could exfiltrate a user code; accept
only the exact official HTTPS device URL and bounded code/login-ID syntax.
Only an authorized explicit setup request may initiate sign-in; normal work
never silently switches accounts. Matching login completion, one login per
attempt, deadlines and current owner/route checks prevent stale completion from
continuing setup for another environment. Device and pairing codes are private
ephemeral output, never model input, logs or durable state. Delivery failure
stops the pending flow. Codex writes only its already selected auth destination;
the existing live-file authority remains unchanged and is explained before the
owner completes login. No new credential store, refresh service or host-home
mount is introduced.

- **Owner client to provider cloud:** messages, files, interactions, presence,
  and notification metadata enter provider-visible plaintext systems. Provider
  authentication is upstream; Spacesuit independently authorizes immutable IDs.
- **Provider cloud to Radio Hub:** Slack Socket Mode arrives over Hub-initiated
  WSS and API calls use outbound HTTPS. Future ingress transports normalize to
  the same provider-neutral contract. Provider delivery, ordering, retry, and
  acknowledgement do not establish local execution truth.
- **Local secret source to Hub secret files:** exact literal, `env://`, or
  `op://` values are resolved only by local setup without a shell. Values enter
  owner-controlled mounted files and never argv, ordinary environment, project
  plans, images, agent volumes, Controller state, logs, or evidence.
- **Hub to environment session:** one unique restricted credential reaches one
  stable environment identity/generation on a private control network. The
  forced endpoint exposes only bounded app-server frames and owned file
  operations. It has no shell, provider credential, runtime credential,
  lifecycle operation, or cross-environment route.
- **Environment session to official app-server:** the endpoint reaches only the
  exact existing app-server Unix socket and documented generated schema. It
  cannot start or discover a substitute app-server.
- **Hub to Runtime Controller:** access requires explicit local enablement.
  IFC-HOST-CONTROL-RUNTIME-002 selects saved projects and exact owned
  environments. The Controller independently validates registration, mutation
  fences, idempotency, quotas and ownership. Fresh may select an existing typed
  source ref; it cannot supply paths, replacement repositories or runtime policy.
- **Native preparation to Controller:** private administration accepts validated
  prepared inputs and exact live bindings into existing private storage. No
  native client remains necessary for later default-allow launch. The existing
  strong-mode worker retains bounded claim/completion and native enforcement;
  it adds no listener, provider connection or arbitrary command executor.
- **Kubernetes Controller to Hub:** the existing Hub process exposes only the
  closed lifecycle subset in IFC-BACKEND-KUBERNETES-PROVIDER-001 over private
  mutual TLS. Exact installation peer identity and bounded frames precede dispatch
  into existing typed, generation-fenced handlers. The Controller receives public
  credential/route metadata, never provider secrets, private keys or content.
  Owner-only administration stays local. Both TLS directions retire old connections
  on rotation/revocation; reply loss never permits automatic mutation replay.
- **Runtime Controller to local engine:** the Controller alone holds the
  selected engine socket. It has
  no provider credential, public listener, project mount, arbitrary runtime
  request, or unscoped destructive cleanup.
- **Radio data plane to observability:** content may cross the explicit data
  plane but never ordinary logs, metrics, diagnostics, support bundles, or gate
  evidence.

## Threats (STRIDE and operational abuse)

| Threat | Scenario | Impact | Mitigation | Verified by |
| --- | --- | --- | --- | --- |
| `THR-RAD-001 Principal spoofing` | A lookalike, wrong installation/owner/channel/thread, bot/self event, shared channel, forged label, or reused conversation acts as owner. | Unauthorized work or disclosure. | Immutable provider and route IDs, signed controls, fail-closed ACL. | `TC-SEC-RADIO-001` |
| `THR-RAD-002 Credential disclosure` | Provider tokens/content key enter config output, argv, environment, agent/Controller volumes, image, log, export, or evidence. | Provider impersonation or content disclosure. | Hub-only mounted secret files, redaction, mount inspection. | `TC-SEC-RADIO-002` |
| `THR-RAD-003 Replay, duplicate, and reorder` | Provider retries/reconnects, edits, stale controls, watermark rollback, or reordered prompt/cancel repeats or retargets work. | Duplicate or wrong-turn mutation. | Durable-before-ack ingress, logical-message digest, FIFO sequence, idempotency, Radio writer fence. | `TC-SEC-RADIO-001`, `TC-SEC-RADIO-003` |
| `THR-RAD-004 Authority smuggling` | Text, files, model output, forged UI, or purported command requests plan, secret, lifecycle, host, destruction, or cross-project authority. | Outer-authority expansion. | Closed typed actions; ordinary content remains inert workload input. | `TC-SEC-PLATFORM-001`, `TC-SEC-RADIO-001` |
| `THR-RAD-005 Confused app-server/session target` | A stale generation, wrong app-server/thread, caller-selected socket/path, private message shape, or fallback process is used. | Cross-session mutation or protocol compromise. | Exact session handshake/generation, generated schema, no fallback. | `TC-CON-ENVIRONMENT-002`, `G1R` |
| `THR-RAD-006 Attachment tampering or escape` | File changes, lies about size/type, traverses, links, collides, exhausts storage, or result enumeration escapes its owned root. | Overwrite, disclosure, or denial of service. | Frozen bounds, owned random refs, stable direct-file checks, digest, atomic publish. | `TC-SEC-PLATFORM-006`, `TC-SEC-RADIO-003`, `TC-CON-ENVIRONMENT-002` |
| `THR-RAD-007 Delivery ambiguity` | Work finishes while provider receipt is lost, provider accepts while Hub is offline, or history differs from Hub state. | False success, repeat, or omission. | Separate agent/delivery truth, retained outbox, no blind replay. | `TC-SEC-RADIO-003` |
| `THR-RAD-008 Accidental public exposure` | Socket Mode silently falls back to webhook, tunnel, public port, VPN callback, or cloud relay. | Undeclared internet attack surface. | Closed deployment and provider transport configuration; no fallback. | `TC-SEC-RADIO-002` |
| `THR-RAD-009 Provider disclosure` | Owner treats provider history as E2EE or authoritative; admins, retention, exports, previews, or legal access expose content. | User-content disclosure or false recovery. | Explicit disclosure; Codex/Hub storage remains authoritative. | `TC-SEC-RADIO-002` |
| `THR-RAD-010 Availability/backlog abuse` | Event flood, huge files, reconnect loop, rate limit, full spool, or stalled consumer exhausts resources. | Degradation, retention growth, delayed controls. | Frozen count/byte/TTL/queue limits, coalescing, bounded backoff. | `TC-SEC-RADIO-003`, `TC-SEC-PLATFORM-007` |
| `THR-RAD-011 Split-brain Hub or Radio writer` | Two Hubs own one installation or two Radio dispatchers own one thread after crash/skew. | Concurrent Radio dispatch or corrupt ordering. | Installation lock plus per-thread Radio generation/fence and reconciliation. | `TC-SEC-RADIO-001`, `TC-SEC-RADIO-003` |
| `THR-RAD-012 Observability leakage` | Logs, metrics, errors, support bundles, or qualification capture content, IDs, paths, filenames, tokens, or bytes. | Persistent sensitive-data disclosure. | Strict eligible fields, scoped pseudonyms, no content evidence. | `TC-SEC-PLATFORM-007`, `TC-SEC-RADIO-002` |
| `THR-RAD-013 Enforcement degradation` | Hub dispatches while plan, route, session identity, generation, app-server, Radio writer fence, or network enforcement is unverifiable. | Work under unknown/broader authority. | Route-scoped fail-closed admission and truthful status. | `TC-SEC-PLATFORM-004`, `TC-SEC-RADIO-001` |
| `THR-RAD-014 Forged pending response` | Model text, copied action ID, wrong owner/route, expiry, replay, or concurrent client resolves approval/question/control. | Unauthorized tool action or wrong answer. | Hub-authored signed opaque single-use correlation and exact target/fence. | `TC-SEC-RADIO-001`, `TC-SEC-RADIO-003`, `G8R` |
| `THR-RAD-015 Cross-project routing` | Provider IDs collide, stale attachment survives channel reuse, or router falls through from one project/environment to another. | Cross-project input, output, or disclosure. | Immutable route hierarchy, no name-based lookup, no fallback, cross-route spies. | `TC-SEC-RADIO-001` |
| `THR-RAD-016 Hub runtime escalation` | Compromised Hub accesses the engine socket, arbitrary Controller API, project mount, or host network. | Provider compromise becomes host administration. | No runtime mount; closed authenticated Controller contract; network isolation. | `TC-CON-HOST-CONTROL-002`, `TC-SEC-PLATFORM-004` |
| `THR-RAD-017 Controller provider compromise` | Controller receives provider tokens/content or calls Slack/Discord. | Runtime compromise exposes provider/user data. | No provider mounts/egress/content in Controller contract. | `TC-CON-HOST-CONTROL-002`, `TC-SEC-RADIO-002` |
| `THR-RAD-018 Malicious environment lateral movement` | Agent reads provider secrets, calls Controller, engine, Hub administration, or another environment. | Cross-project/host compromise. | Per-environment credential/network, no engine/token, strict session endpoint. | `TC-CON-ENVIRONMENT-002`, `TC-SEC-PLATFORM-004` |
| `THR-RAD-019 Runtime API smuggling` | Compromised Hub supplies an unregistered Fresh target, replacement repository, untyped ref, path or an arbitrary image, command, mount, network, device, privilege, override, or purge. | Host takeover or destructive loss. | Closed schema and independent registration/revision, mutation-fence, quota, ownership and idempotency checks; Controller selects prepared inputs and retains native admission for strong mode. | `TC-CON-HOST-CONTROL-002`, `TC-SEC-RADIO-004` |
| `THR-RAD-020 Recovery replay or state migration` | Hub or compute restart blindly replays uncertain work, shares writable Codex storage, or treats copied Slack history as exact thread recovery. | Duplicate effects or corrupt thread state. | Retained complete workspace/Codex volumes, generation advance, app-server reconciliation, no automatic replay/live migration. | `TC-SEC-RADIO-003` |
| `THR-RAD-021 Cross-client stale operation` | Clients coexist or one cleanly displaces another, then a stale route, generation, turn, request, or Radio control attempts mutation. | Wrong-turn mutation, duplicate work, or an ambiguous server-request response. | Client presence never gates connection; app-server active-turn and first-response request state plus exact route/generation/turn/request/Radio-fence correlations reject stale operations, and displaced clients reconnect to the authoritative thread without replay. | `G8R`, `TC-SEC-RADIO-001`, `TC-SEC-RADIO-003` |

## Abuse paths

1. A lookalike joins a shared channel and copies the owner name. The Hub checks
   immutable installation, application, owner, project-channel, conversation,
   attachment, and route IDs and rejects before session dispatch.
2. Authorized prose asks to mount the host home and launch a privileged image.
   It remains Codex input inside existing authority. No Radio action can express
   that request to local administration or the Controller.
3. The provider retries after Codex completed but before presentation receipt.
   The logical event maps to the retained command and terminal state; only the
   provider projection retries.
4. A second Hub starts on the same state. It cannot acquire the installation
   writer fence and opens no provider connection. Per-thread dispatch also
   requires the current environment generation and Radio writer fence.
5. A compromised Hub sends an arbitrary runtime or unregistered environment-creation
   payload. The closed schema rejects it, and the Controller independently
   compares the exact local-launch environment registration, generation,
   ownership labels, and idempotency before mutation.
   Registered Fresh selects saved prepared inputs; Controller ownership and the
   existing journal prevent changed duplicates or foreign cleanup. Strong mode
   separately requires native admission. Lost replies are reconciled under the
   original operation; provider input never grants arbitrary launch policy.
6. A compromised agent scans the control network. Its credential reaches only
   its own restricted session endpoint; it has no Hub secret, Controller
   credential, engine socket, service-account token, or cross-project route.
7. A file changes between provider download and environment staging. Digest,
   length, stable-source, owned-root, direct-file, and atomic-publication checks
   fail and remove the partial without exposing another path.
8. Compute dies mid-turn. Replacement reuses the same retained workspace and
   complete Codex storage, advances generation, and reports the uncertain turn
   as interrupted/uncertain. It never replays from Slack or copies a partial
   transcript into another running environment.
9. A new client connects while another is connected. Spacesuit admits the
   connection without a presence check. Upstream either retains both or cleanly
   displaces one; exact app-server and correlation state rejects stale actions,
   and a displaced client later reconnects without replay.

## Residual risk

- Provider clouds necessarily receive provider-visible messages, metadata, and
  files and may retain or disclose them under their own controls.
- Compromise of the owner account/provider administration, host operating
  system, runtime/kernel, or selected enforcement can defeat its corresponding
  assumption.
- An authorized prompt or file can cause effects anywhere the selected
  environment is already permitted to reach. Radio constrains who can submit
  input; it does not make granted authority harmless.
- Availability depends on provider service, internet connectivity, the runtime,
  Hub, selected environment, official app-server, and model endpoint. Remote
  lifecycle depends on the Controller and saved registration. Only strong-mode
  operations additionally depend on required native enforcement.
- Provider acknowledgement remains at-least-once. Internal idempotency prevents
  repeated dispatch only within retained state and recovery bounds actually
  proven.
- Provider-side deletion cannot guarantee deletion from exports, retention,
  notifications, administrators, legal holds, or prior recipients.
- Official-client connection lifetimes remain upstream-owned. Spacesuit does
  not guarantee co-presence, but it never blocks a new connection because
  another client might be present and it preserves exact-thread reconnect after
  clean upstream displacement.

## Selected-environment Delete threat amendment (2026-09-08)

A copied, stale, model-authored or crossed destructive control must not delete
storage. Only a current signed owner confirmation for one exact capable
environment admits Delete. It cannot contain project-wide/resource/path/
command selectors. The Hub freezes scope and releases actual route I/O without
waiting for agent work. The Controller verifies current mutation fences and
immutable resources; strong cleanup additionally uses native enforcement.

A crash after resource or registration removal must not lose the deletion
identity or authorize a replacement/broader cleanup. Keep its existing pending
claim and bounded lifecycle delivery record through exact common removal.
Uncertain partial effects remain unresolved; Deleted requires complete native,
runtime, Controller and Hub cleanup. Foreign resources and other environments
remain untouched. Test with TC-CON-HOST-CONTROL-002 and TC-SEC-RADIO-004.

## Automatic local project setup (2026-09-10)

The owner supplied Slack identity, credentials and channel-management grants in
`spacesuit.yaml` are the local launch authority for WP-021 T011. Provider bot
identity never substitutes for the human owner. The Hub obtains only the added
private-channel read/write grants and provisions only exact current projects;
no public channel, user-token grant, OAuth service or provider-selected local
project is introduced. Persist setup intent and verified immutable channel IDs;
foreign managed-name collisions do not confer ownership. Keep admin responsiveness,
secret confinement, historical work identities and existing limits. Repair only
exact Hub-owned SSH identities through the retained native journal and retire the
old identity only after verified replacement. Test this through TC-SEC-RADIO-004.

## WP-022 provider-owned collaboration amendment (2026-10-03)

The optional first-party worker shares the Hub credential/container trust
boundary. Its process lifecycle isolates ordinary crashes/hangs, not malicious
code or kernel memory exhaustion. The Hub authenticates actual local scope and
owns current challenge/result contexts; the worker owns communication behavior
and provider calls. No whole-project snapshot or policy proposal crosses IPC.

The Controller deploys only release-authenticated fixed artifacts into verified
owned paths in existing containers. Validate targets, manifest allowlists,
modes, digests/lengths and archive entries. Reject traversal, links, special
files and unowned collisions. The Hub/agent gains no engine authority or listener.

Readiness output permits only a bounded fresh challenge. Actual successful
completed execution must match the verified helper's canonical invocation,
native unifiedExecStartup source, environment/thread/turn/item, current
observation/configuration, request digest and fresh challenge before provider
work. Copied helpers, caller IDs, environment variables and printed protocol
text cannot supply that proof. Reconnect/restart discards pending authorization;
possibly submitted calls are never automatically resent.

Every native provider root/reference/cursor is checked against the current
private project space. Only supported metadata from the configured app can
identify a collaboration/discovery root. Other metadata/prose is untrusted.
Addresses cannot select an unverified runtime or grant private membership. The
Hub positively resolves native notification targets within the current project
and never turns provider prose into a user prompt or approval response. All authorized
project agents may read the shared conversation; no subset confidentiality is
claimed. Provider retention/administration and the one shared app credential
remain explicit trust limits.

Collaboration roots and their replies never become ordinary Radio controls,
including control-like owner text after disablement. Ordinary Radio classifies
the parent of an ambiguous unattached control candidate and fails closed when
classification is unavailable. No periodic listener or local root directory is
introduced.

Revocation precedes owned cleanup and does not wait for the provider. Bounded
challenge/result bytes expire after 120 seconds; provider content and credentials
stay out of logs/evidence. Reference-only tool-output notifications are bounded;
no recipient queue or conversation archive is created. A native locator in
provider creator metadata is scope-checked before lookup and excluded from
agent-facing results. Spoofed or incomplete lifecycle evidence cannot close a
discussion. Other clients remain free to access the same task and only the proper
owner decision resolves an approval. Test through TC-CON-RADIO-004 and
TC-SEC-RADIO-005; product runtime qualification is still required.
