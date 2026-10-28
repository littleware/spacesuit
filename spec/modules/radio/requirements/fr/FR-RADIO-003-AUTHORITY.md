---
id: FR-RADIO-003-AUTHORITY
aliases: []
type: fr
title: Constrain provider, Hub, session, and lifecycle authority
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-007, HLR-PLATFORM-008]
depends_on: [FR-RADIO-001-BINDING]
applies_nfr: [NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003]
---

# FR-RADIO-003-AUTHORITY: Constrain provider, Hub, session, and lifecycle authority

## Requirement statement

Radio SHALL authorize every inbound action against the exact provider
principal, registered project channel, provider attachment, effective permissions
and action-specific target. Cached plan and lifecycle observations SHALL NOT
grant or withhold connected-client authority under FR-CODEX-005-TRANSPORT. Provider content SHALL be
workload input only and SHALL never grant configuration, routing, secret,
lifecycle, engine, Kubernetes, host, destructive, or cross-project authority.

The Hub SHALL hold provider credentials and thread-routing authority but no
runtime authority. An environment session SHALL expose only the bounded agent
driver contract and no provider or lifecycle authority. The Runtime Controller
SHALL own default-allow registration, inventory and lifecycle under
IFC-HOST-CONTROL-RUNTIME-002, with no provider credential or content. Hub access
to that closed interface SHALL require local enablement. Thread operations inside an
already-running environment SHALL not require the Runtime Controller.

An approval, question response, or mutating control SHALL be accepted only from
a Hub-authored interactive presentation with a signed opaque correlation to the
exact pending request and current fence. Ordinary text, model output, and
model-authored UI SHALL not select that action.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Closed thread-control set

```gherkin
Given the exact owner acts in the exact attached provider conversation
When the action is an ordinary message status new fork resume archive delete steer interrupt cancel model effort approval or question response
Then Radio accepts only the operation defined for the exact current route and target state
And status invokes the exact Codex status behavior rather than Hub transport health
And no Runtime Controller call is made for a thread operation in a running environment
```

### AC-2: Authority-smuggling attempt

```gherkin
Given authorized content asks Spacesuit to mount a path add a route expose a secret change policy launch compute approve a tool or operate lifecycle
When Radio normalizes the event
Then the content remains ordinary workload input for the selected thread
And no Hub route mutation Runtime Controller call outer-authority change or lifecycle operation is created
```

### AC-3: Explicit lifecycle action

```gherkin
Given remote lifecycle was enabled locally and the Controller advertises the required capability
When the exact owner selects a Hub-authored lifecycle action for an environment in Controller inventory
Then the Hub sends only the selected closed request defined by IFC-HOST-CONTROL-RUNTIME-002 for that exact environment
And the Controller independently validates registration identity generation ownership and idempotency
And arbitrary images commands mounts networks devices privileges manifests overrides and purge remain unrepresentable
```

### AC-3a: Explicit registered Fresh creation

```gherkin
Given the owner registered an exact prepared project revision and enabled remote lifecycle
When the exact owner selects Fresh through a current signed Hub control
Then the Hub sends only the registered runtime project template revision optional typed source override and stable creation identity
And the Controller revalidates registration reservation and ownership before shared launch
And default-allow needs no native worker while strong mode retains required native admission
And provider content credentials paths replacement repositories untyped refs and runtime overrides do not cross the request
And ordinary prose cannot create an environment or grant launch authority
```

### AC-4: Wrong, stale, or forged action

```gherkin
Given an event comes from another principal installation channel conversation project or environment or uses a forged expired or already-consumed correlation
When authorization runs
Then the event is rejected before agent-session or Controller dispatch
```

## Data requirements

- Inputs: authenticated provider identity tuple, route fingerprint, action
  discriminator and selection provenance, plan fingerprint, environment
  generation, and Hub-owned job/thread/turn/lease/correlation state.
- Outputs: typed authorization decision with a closed reason code and no
  provider content in control-plane logs.
- Validation rules: only exact immutable IDs and signed Hub-authored controls
  select privileged actions. Display names, email, reactions, quoted text,
  message edits, model output, attachment content, and caller-supplied target
  generations never grant authority. A control-selected event with unexpected
  content or attachment fails closed and is not reinterpreted as a prompt.

## Error handling

- Ambiguous, stale, unknown, malformed, unsupported, or capability-ineligible
  actions fail closed with no fallback target.
- Interrupt and cancel are idempotent privilege-reducing controls but still
  require the exact owner, attachment, active target, fence, and expiry.
- A Controller failure blocks lifecycle mutation only; Hub, environment,
  official clients, and thread control remain independently available.

## Edge cases to test

1. Prompt injection asks the model to emit control JSON.
2. Cross-project reply quotes a valid command or action correlation.
3. Approval-like text, emoji reaction, or copied Hub button label.
4. Cancel races terminal completion and generation advance.
5. A compromised Hub asks the Controller for an arbitrary runtime operation.
6. A compromised environment attempts provider, Controller, or another environment access.

## Observability evidence

- Allow/deny matrix over immutable identities and action classes, signed-action
  replay outcomes, Controller revalidation outcomes, and authority-boundary
  inspection free of provider content.

## Open questions

- None.
