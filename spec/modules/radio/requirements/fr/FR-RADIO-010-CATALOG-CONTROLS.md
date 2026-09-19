---
id: FR-RADIO-010-CATALOG-CONTROLS
aliases: []
type: fr
title: Drive models efforts and textual commands from the live Codex catalog
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-24'
updated: '2026-08-24'
derived_from: [HLR-PLATFORM-008]
depends_on: [FR-RADIO-004-AGENT-DRIVER]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
---

# FR-RADIO-010-CATALOG-CONTROLS: Drive models efforts and textual commands from the live Codex catalog

## Requirement statement

Spacesuit SHALL query `model/list` from each pinned official app-server and
render only its non-hidden models, service tiers, default selections, and
ordered `supportedReasoningEfforts`. It SHALL preserve the advertised order,
validate a selection against the current catalog, and apply model or effort
only through documented thread/turn settings. No model name, effort name, or
ordering SHALL be hard-coded as product truth.

Spacesuit SHALL also recognize the complete built-in slash-command catalog,
canonical names, aliases, inline-argument rules, and availability constraints
from the pinned Codex client source. Each entry SHALL have one reviewed
disposition: exact app-server/Hub operation, meaningful Slack-native
presentation equivalent, or explicit upstream-client-only result. Unknown,
ambiguous, stale, or unavailable commands SHALL NOT be forwarded to the model
or approximated.

Ordinary Slack messages SHALL remain ordinary user prompts. Because Slack
app-defined slash commands cannot execute inside message threads, the reliable
text form SHALL be `@Spacesuit /command [arguments]`; the Hub SHALL also
define an unambiguous escape that sends slash-looking text literally as a
prompt. Buttons, selects, and modals SHALL invoke the same typed operations as
the textual forms.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Live model and effort selection

```gherkin
Given two app-servers advertise different ordered model and effort catalogs
When the owner opens model controls for either agent and selects a valid option
Then Slack shows only that agent's current catalog in server order
And Spacesuit applies the selection to the documented next-turn setting for only that agent
And a removed stale or unsupported option is rejected before turn start
```

### AC-2: Full textual command recognition

```gherkin
Given the exact pinned Codex built-in command source and aliases
When the contract test enumerates every command and the owner invokes applicable commands through Slack text
Then every catalog entry has an explicit reviewed disposition
And meaningful operations preserve their exact target and semantics
And terminal-only commands say they require the upstream client
And no command string is silently treated as a model prompt
```

### AC-3: Literal slash-looking prompt

```gherkin
Given the owner intends text beginning with a slash to reach the model literally
When the owner uses the documented literal-message escape
Then the exact text is sent as ordinary user input
And no Hub control executes
```

## Data requirements

- Inputs: live `model/list`, current thread settings, pinned source command
  catalog, signed Slack action correlation, and ordinary owner text.
- Outputs: typed model/effort request, versioned command-disposition table,
  Slack controls, and explicit client-only/unsupported result where applicable.
- Validation rules: hidden and unsupported models are not offered; effort
  ordering comes from the server array; catalog drift fails the compatibility
  check until every new, removed, or changed command is reviewed.

## Error handling

- Catalog unavailable or changed yields a visible refresh-required result; it
  never falls back to remembered model or effort strings.
- A command unavailable during the current task state is rejected with the
  exact state reason and no side effect.

## Edge cases to test

1. Hidden models, server reorder, retirement, reroute, and different catalogs
   across projects.
2. Aliases, Unicode and spaced arguments, malformed quoting, and stale buttons.
3. Pinned-source command addition, removal, rename, availability change, and
   terminal-only commands such as theme, keymap, Vim, pets, raw, and title UI.
4. A malicious prompt, agent output, or attachment containing command syntax.

## Observability evidence

- Pinned source revision, app-server catalog digest, complete disposition
  report, typed operation trace, and no-model-forwarding negatives.

## Open questions

- None.
