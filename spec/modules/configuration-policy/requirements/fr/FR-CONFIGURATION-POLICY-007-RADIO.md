---
id: FR-CONFIGURATION-POLICY-007-RADIO
aliases: []
type: fr
title: Represent Radio as an explicit optional capability
status: draft
module: configuration-policy
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-02'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-007]
depends_on: [FR-CONFIGURATION-POLICY-002-PLAN, FR-CONFIGURATION-POLICY-003-CAPABILITY]
applies_nfr: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
---

# FR-CONFIGURATION-POLICY-007-RADIO: Represent Radio as an explicit optional capability

## Requirement statement

The configuration compiler SHALL represent Radio as the closed canonical
capability `capabilities.radio`, resolve omission or ancestor suppression to
disabled with no effects, bind an enabled Radio component plan to the accepted
provider contract and exact plan fingerprint, and prohibit provider messages,
operational selectors, or local binding state from enabling or broadening that
capability. The authored Radio subtree MAY additionally contain the bounded
immutable human owner ID used for automatic launch registration. It MAY contain
the two Slack token values
as correctly typed literals or closed `env://` or `op://` secret references;
the compiler SHALL remove those values before canonical output, component-plan
input, configuration identity, diagnostics, or evidence is produced.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Omitted Radio

```gherkin
Given .devcontainer/spacesuit.yaml omits capabilities.radio
When the plan is compiled
Then Radio resolves disabled with no provider credential connection state spool staging or driver effect
```

### AC-2: Explicit enablement

```gherkin
Given capabilities and capabilities.radio are explicitly enabled
When the plan is accepted
Then the resolved plan contains the canonical Radio path and a radio component-plan digest
And later local pairing and binding cannot alter that plan
And configured Slack token values or references are absent from the resolved plan
```

### AC-3: Authority-smuggling input

```gherkin
Given Slack content a backend default or a CLI selector requests Radio or a wider remote action
When configuration and plan resolution run
Then no capability is created or broadened
And only the authored closed configuration controls enablement
```

## Data requirements

- Inputs: strict authored `capabilities.radio.enabled`, optional closed
  `capabilities.radio.slack.appToken` and `botToken` values, optional
  `ownerUserId` and `channelName` (public `radio.slack.channel_name`, 1–256
  characters), ancestor state,
  and immutable provider feasibility facts without grants.
- Outputs: canonical capability record, redacted component-plan binding, plan
  fingerprint, and no provider/user-content fields.
- Validation rules: each token is either a correctly typed literal, an exact
  `env://NAME` reference, or an exact `op://vault/item/field` reference. No
  partial interpolation, free-form transport, principal, path, SDK method,
  remote action, or provider fragment is accepted in v1 config. A disabled
  Radio capability rejects Slack token fields.

## Error handling

- Unknown Radio fields or values fail before credential resolution or service
  mutation; unavailable provider/app-server-client prerequisites are feasibility errors,
  not silent disablement.

## Edge cases to test

1. Enabled Radio beneath a disabled root capability.
2. Stale local binding names a previous plan fingerprint.
3. Token literal rotation versus environment/1Password reference resolution,
   including absent sources and redacted canonical output.
4. A future transport name is added to the v1 subtree.

## Observability evidence

- Canonical plan snapshots, parent-path records, component-plan digest,
  no-effects spies, and content/token sentinel scans.

## Open questions

- None.

## Optional WP-022 communication configuration

Collaboration SHALL require an explicit per-project opt-in beneath
enabled Radio. Omission and parent suppression SHALL
grant no collaboration authority, exposure, state or background work. Reuse the
registered project's provider/owner setup; payload presence, registration or
incoming content SHALL NOT enable it. Effective revision and generation SHALL
fence stale requests before resource cleanup.

IFC-CONFIGURATION-POLICY-PLAN-001 v9 and WP-022 contracts/collaboration.md specify
the closed enabled/instructions fields, defaults/precedence, native task scope,
provider-owned operations, context sources, explicit application triggers and
partial readiness. Owned setup records one private companion channel and lobby
for the registered project, preserving ordinary task placement. Configuration
maintains no roster or user-selected provider anchor. Unsupported former fields SHALL fail visibly
before mutation and require an explicit owner configuration edit.
Unknown configuration continues to fail closed. This draft does not claim G11
acceptance. Test the
extension through TC-ACC-RADIO-004, TC-CON-RADIO-004 and TC-SEC-RADIO-005.
