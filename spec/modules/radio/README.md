# Radio module

Radio is the optional provider-neutral remote control surface for one Spacesuit
owner. One installation-scoped Rust Radio Hub serves all registered projects,
environments, and Codex threads. Slack Socket Mode is the first provider
adapter. The ordinary product remains fully usable when Radio is absent or
disabled.

## Responsibilities

- Register immutable provider installations and project channels through local
  owner operations, then route each provider root/reply to one exact Codex
  thread attachment.
- Maintain provider connections and credentials, project/environment/thread
  routing, ACLs, notification policies, bounded durable delivery, encrypted
  spool, attachment staging, Mission Control projections, and visible health.
- Use one fenced execution core per Codex thread for new, fork, resume, status,
  model, effort, steer, interrupt, archive, delete, approvals, questions,
  attachments, results, ordering, deduplication, recovery, and cross-client
  exact-thread access.
- Reach each environment only through
  `IFC-ENVIRONMENT-RADIO-SESSION-001`, which carries the documented Codex
  app-server driver and bounded file operations for one authenticated stable
  environment identity and generation.
- Keep provider credentials and provider egress in the Hub; keep workspace,
  complete Codex storage, project tools, and the official app-server in each
  environment. Codex storage remains authoritative; providers are projections.
- Present only Hub-authored signed interactive controls. Provider prose, model
  output, repository content, and attachments cannot select authority.
- Invoke the existing Runtime Controller for pre-authorized registered project
  launch and environment lifecycle when remote controls are enabled. Default-allow
  needs no native worker; strong mode retains native admission. Thread control in
  a running environment never needs runtime authority.

## Non-responsibilities

- Radio is not a replacement Codex TUI, terminal proxy, model gateway, raw
  protocol interface, remote shell, transcript database, or orchestration
  engine.
- The Hub has no engine socket, runtime-management credential, project mount, model
  credential, arbitrary host runner, or destructive lifecycle authority.
- Radio does not grant configuration, secret, policy, runtime, host,
  cross-project, or other outer authority from provider content.
- Radio provides no Spacesuit cloud account, mobile client, browser client,
  VPN, or E2EE claim. HTTPS provider ingress and Discord are later adapters.

## Contracts

- Consumes `IFC-RADIO-PROVIDER-001` from provider adapters.
- Consumes `IFC-RADIO-AGENT-DRIVER-001` through the authenticated
  `IFC-ENVIRONMENT-RADIO-SESSION-001` boundary.
- Mission Control conditionally consumes `IFC-HOST-CONTROL-RUNTIME-002` for
  registered lifecycle and Fresh-creation actions.
- Uses configuration and projection contracts for immutable registrations,
  accepted plans, and local secret resolution.

## Cardinality and identity

One installation has one Hub and may have several projects. A project may have
several environments; an environment may have several Codex threads; a Codex
thread may have provider attachments. Stable identity is:

```text
RuntimeId
  ProjectId
    EnvironmentId + EnvironmentGeneration
      CodexThreadId
        ProviderAttachmentId
```

Container and provider runtime IDs are observations. Threads in one environment share its
workspace and Codex store. Independently writable parallel agents require
separate environments and separate workspace/Codex volumes. Sharing a writable
`CODEX_HOME` or moving a live thread between independent environments is not
supported.

## Delivery and recovery

Provider delivery is at least once and internally idempotent. Hub routes,
watermarks, leases, bounded in-flight correlations, and outbox state are
durable; content is encrypted and TTL-bound. Restart reconciles from the Hub
journal and official app-server state and never blindly replays an uncertain
turn. Exact compute replacement retains both workspace and complete Codex
storage for the same environment while advancing its generation.

WP-021 owns the Hub, multi-project routing, Mission Control, environment
sessions, optional Runtime Controller integration, multiple environments,
recovery, and strong-network separation. Kubernetes control-plane realization
is deferred; existing external kubeconfig behavior remains unchanged. WP-022 is a
separately activated communication-only package after G10; it adds logical
direct/group rooms with owner-visible private provider mirrors and optional
human-attributed route-owner participation. Radio owns its optional policy
worker; the Hub alone owns authority, durable state and delivery. The existing
Controller deploys/removes the fixed container payload and eligible agent
command/skills. Default images/binaries exclude exclusive collaboration code,
and WP-022 adds no host executable or new deployment unit. Cross-project rooms
remain default-deny and deferred; WP-022 adds no task assignment, orchestration,
voting, review, QA, agent migration, collaboration storage system, or
transcript database.
