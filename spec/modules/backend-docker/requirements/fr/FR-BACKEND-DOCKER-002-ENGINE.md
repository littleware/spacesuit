---
id: FR-BACKEND-DOCKER-002-ENGINE
aliases: []
type: fr
title: Realize explicit denied mediated raw host and private engine choices
status: active
module: backend-docker
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-11-19'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-PERF-002, NFR-PLATFORM-SEC-001]
---

# FR-BACKEND-DOCKER-002-ENGINE: Realize explicit denied mediated raw host and private engine choices

> **Current v1 delivery bound (2026-08-23):** realize `deny` and `raw`, each
> crossed with private-engine deny/allow. The typed `mediated` value is reserved
> but its realization and positive scenarios are deferred under `SCOPE-037`;
> selecting it must fail before Docker mutation or credential release.

## Requirement statement

The system SHALL realize explicit host-engine `deny`, `mediated`, or `raw` and
independent environment-private-engine allow or deny so backend selection
grants no engine and each effective authority is inspectable and negatively
tested. `mediated` SHALL expose only the closed native Spacesuit operations and
enroll every child before start. `raw` SHALL be reported as
host-administrative expanded authority and SHALL never receive a verified
policy-containment verdict.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Private engine only
```gherkin
Given host engine is denied and private engine is explicitly allowed
When engine realization completes
Then private Docker works inside owned state while host sockets endpoints credentials and sentinels remain unreachable
```

### AC-2: Engine denied
```gherkin
Given private and host engine capabilities are denied
When every governed origin probes control endpoints
Then all probes fail and inspection reports host denied private denied and effective engine authority none
```

### AC-3: Engine denial cannot be proven
```gherkin
Given host or private engine access is denied but an endpoint credential proxy or control path remains reachable or unverifiable
When engine preflight runs
Then DKR_HOST_ENGINE_DENIAL_UNPROVEN blocks startup before credentials or project execution
```

### AC-4: Raw host engine only
```gherkin
Given the generated default or another configuration explicitly selects raw access to the selected host engine and private engine is denied
When engine realization completes
Then only the configured host endpoint works and authority reporting records host-administrative access while private engine endpoints remain unreachable
And plain Docker CLI commands from a managed SSH login or remote command reach the same selected engine as direct execution
```

### AC-4a: Strict host-engine denial
```gherkin
Given strict configuration explicitly denies host engine access and provides no host endpoint
When every governed origin probes sockets named pipes TCP endpoints vsock paths runtime APIs proxies endpoint credentials environment indirection and alternate control paths
Then every probe fails or startup is blocked and no host-engine denial claim is published without complete current evidence
```

### AC-4b: Mediated host engine

Deferred; this scenario is not a WP-011, G6, or current v1 acceptance cell.
```gherkin
Given host engine access is mediated and private engine is denied
When a supported typed child request is submitted
Then no raw engine transport or Docker-compatible API is reachable and the child starts only after validation policy enrollment and external verification
```

### AC-5: Non-denied host engine plus private engine
```gherkin
Given host engine is explicitly raw or mediated and environment-private engine is explicitly allowed
When engine realization completes
Then both configured endpoints work independently and inspection reports each authority storage lifecycle and resource bound separately
```

### AC-6: Private-engine requirements fit resolved authority
```gherkin
Given private-engine access is allowed
When discovery reports its rootless or rootful mode storage driver snapshotter and exact privilege requirements
Then creation proceeds only if every required privileged capability seccomp namespace and no-new-privileges setting is within the resolved authority
```

## Data requirements

- Inputs: Independent effective host-engine and private-engine decisions, exact
  closed `{kind, targetDigest}` configured host endpoint identity when raw or
  mediated, a closed mediation binding when mediated,
  private-engine limits and persistence disposition, governed-origin inventory,
  runtime endpoint facts, and typed private-engine discovery including daemon
  mode, storage driver, snapshotter, and runtime-security requirements.
- Outputs: Separate host/private authority verdicts and probe evidence, the
  exact requested endpoint and mediation identities on every non-denied host observation,
  configured host endpoint exposure or denial, owned private-engine resources
  and storage receipt, and residual-authority report.
- Validation rules: Backend selection grants neither engine; never redirect one
  engine request to the other; non-denied host access requires and deny
  forbids endpoint identity; mediated requires and raw forbids a mediation
  binding; expose only the exact configured identity; require semantic
  equality from resolved plan through provider request and authority
  observation; and prove every denied endpoint unreachable from every governed
  origin. A dropped or changed identity is `DKR_CONTRACT_MISMATCH` before the
  observation is accepted. A missing, unverifiable, or broader private-engine
  requirement is `DKR_ENGINE_INCOMPATIBLE`; rootless/rootful, storage driver,
  snapshotter, or privilege behavior is never silently substituted. The
  generated initialization configuration's explicit selected-backend raw
  grant is reported as host-administrative authority and never as contained. The strict
  explicit deny is admitted only after every applicable origin proves the host
  engine unreachable.

## Error handling

- `DKR_HOST_ENGINE_DENIAL_UNPROVEN` is non-retryable until all denied paths are removed and re-probed. Unsupported private-engine isolation returns `DKR_CAPABILITY_UNSUPPORTED`.
- Private-engine creation retries by owned receipt and preserves its declared storage disposition; host endpoint failure never causes private-engine substitution.

## Edge cases to test

1. host endpoint supplied through a Unix socket, Windows named pipe, proxy, or credential-bearing environment.
2. private-engine storage marked durable, replaceable, or ephemeral.
3. endpoint becomes reachable after initial denial verification.
4. descendant build, Compose, registry, or service attempts an alternate engine endpoint.
5. request or observation drops the non-denied endpoint or mediation identity
   or changes its kind, target digest, policy digest, or evidence identity.
6. a rootful or privileged private-engine mechanism is available but the
   resolved privilege authority permits only rootless/non-privileged behavior.
7. private-engine storage driver or snapshotter differs from its discovery
   record between preflight and creation.
8. generated raw host-engine grant is hidden as a backend default or its residual
   administrative authority is omitted.
9. strict host-engine deny leaves a socket, named pipe, TCP endpoint, vsock
   path, runtime API, proxy, endpoint credential, environment indirection, or
   alternate control path reachable from any governed origin.
10. mediated mode exposes a raw engine transport, Docker-compatible API,
    generic proxy, or operation outside its closed typed contract.
11. a mediated child starts before validation, network enrollment, or external
    verification.

## Observability evidence

- Logs: `operation_id` from the engine realization receipt and the existing typed failure code.
- Metrics: `unauthorized_endpoint_reach_count` counts successful forbidden endpoint probes in the required authority matrix.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Four-combination deny/raw by private deny/allow authority matrix on the
  Windows reference cell; mediated realization is deferred. Endpoint and credential
  reachability probes from every origin, private-engine daemon/storage/
  snapshotter/privilege discovery plus post-create inspection, private-engine
  limits and storage inspection, host sentinels, authority report snapshots,
  and denial-drift fault injection.

## Open questions

- None.
