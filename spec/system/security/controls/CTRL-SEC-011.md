---
id: CTRL-SEC-011
aliases: []
type: security-control
title: Outbound-only Radio and Hub-isolated provider credentials
status: draft
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-30'
satisfies_nfrs: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
compliance: []
scope: system
---

# CTRL-SEC-011: Outbound-only Radio and Hub-isolated provider credentials

## Control intent

Keep the Radio internet boundary outbound-only, isolate provider credentials
to restrictive files mounted only into the unprivileged Radio Hub, constrain
each Hub-to-environment path to a private authenticated session, keep runtime
authority in a separately enabled optional Runtime Controller, and make Slack
disclosure explicit.

## Implementation guidance

- Generate a least-privilege local app manifest for one owner-controlled Slack
  workspace and require explicit owner installation and binding.
- Use ordinary outbound DNS and initiate only Slack Socket Mode WSS and Web API
  HTTPS over TCP 443 from the installation-scoped Hub workload. Do not publish
  a Spacesuit DNS record, open a public listener, register an Events API request URL, require
  an inbound port, tunnel, or VPN, or fall back to a Spacesuit
  relay, account, cloud service, or custom client.
- Permit app-level and bot token settings only in the closed host
  `capabilities.radio.slack` fields as correctly typed literals or exact
  `env://`/`op://` references. Remove them before canonical output and plan
  compilation, resolve them only during installation provisioning, write the
  resulting values to restrictive secret files, and mount those files read-
  only and exclusively into the Hub. Never project token bytes into the resolved plan,
  argv, process environment, Runtime Controller, agent session, managed
  environment, app-server messages, project workspace, logs, diagnostics,
  metrics, default telemetry, images, build contexts, exports, archives, or
  support bundles.
- Run the native Rust app-server client in the Hub. Give the Hub no Docker-
  compatible engine endpoint, runtime-management credential, project workspace
  mount, or general host-control interface.
  Route every app-server frame and bounded attachment/result operation through
  one private authenticated generation-fenced session in the selected
  environment. Never publish an app-server container port or general
  forwarding path.
- Deploy the Runtime Controller only when remote environment lifecycle was
  explicitly enabled in advance. It alone may receive the selected engine
  endpoint, and its authenticated interface accepts only observe or retained
  stop for exact environments registered by local launch, plus restart for
  default-allow environments. Give it no remote environment-
  creation operation, provider secret, provider listener, project mount,
  arbitrary command, or arbitrary runtime option.
- Consume only the exact generated documented app-server schema accepted by
  G1R. Do not parse or drive the native TUI, kill an inferred process, use a
  private method, persist raw frames as a product contract, or implement the
  model API. The per-environment session is the smallest Rust adapter needed
  for identity/generation fencing and bounded file operations; it is not a
  provider relay, general shell, protocol proxy, or lifecycle controller. No
  second app-server, agent container, or general control sidecar exists.
- Before Radio enablement, disclose that Slack receives plaintext messages,
  filenames, attachments, questions, responses, and metadata; Radio provides
  no E2EE. Name Slack administration, app scopes, retention, exports,
  notifications, availability, rate limits, and deletion limits.
- Collect only provider permissions and user data required for the selected
  v1 actions. Keep Radio content out of product observability, diagnostics,
  default telemetry, release evidence, and support bundles.

## Verification

- Execute `TC-SEC-RADIO-002` with network inspection proving the Hub has zero
  public listening socket or inbound provider request path and only ordinary
  DNS plus the declared outbound Slack WSS/HTTPS over TCP 443 destinations.
  Prove each agent-session endpoint is private and authenticated and official
  Remote mode exposes only its authenticated host-loopback tunnel.
- Inspect live local-container definitions to prove the Hub has no engine
  endpoint, runtime-management credential, project mount, or
  privileged capability; every agent session has neither provider nor runtime
  credentials; and the optional Runtime Controller has only its selected
  bounded runtime credential and no provider secret, listener, or project
  mount.
- Scan redacted canonical configuration, process arguments, environments,
  mounted-file inventories, plans, state projections, Hub/Controller/session
  boundaries, app-server payloads, workspaces, logs, diagnostics, metrics,
  images, exports, archives, crash/error paths, and disable/uninstall state for
  credential canaries. Prove provider-secret files are restrictive and mounted
  only into the Hub.
- Exercise missing/invalid scopes, token rotation and revocation, Slack
  disconnect, attempted webhook/public-tunnel/relay configuration, stale
  app-server generation, forged/cross-environment sessions, unsupported app-
  server operations, attempted Hub runtime access, attempted Controller
  provider-secret access, and disclosure refusal.

## Evidence

- Redacted app scope and manifest summary, connection-direction and listener
  inventory, mounted-secret and credential-flow proof, Hub/Controller/session
  authority inspection, canary scan results, session/tunnel authentication
  evidence, app-server version/schema/capability evidence, disclosure
  acknowledgement, provider retention classification, and denied fallback
  records.
