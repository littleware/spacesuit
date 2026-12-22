---
id: FR-RADIO-002-SLACK-SOCKET
aliases: []
type: fr
title: Use Slack through outbound Socket Mode and Web API connections
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-007]
depends_on: [FR-RADIO-001-BINDING]
applies_nfr: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003]
---

# FR-RADIO-002-SLACK-SOCKET: Use Slack through outbound Socket Mode and Web API connections

### Recovery across Slack outages

Radio SHALL restrict thread reply reconciliation to the verified lower
checkpoint and the fixed end of the missing interval. A process restart SHALL
retain unfinished bounds and confirmed progress. A reply-method rate limit
SHALL survive restart and govern all affected routes until Slack's deadline.

## Requirement statement

The v1 Slack adapter SHALL run in the installation-scoped Radio Hub and use
only Hub-initiated Socket Mode WSS and
authenticated Slack Web API HTTPS connections for a user-created,
workspace-local app installed from the supplied manifest, with no public
Spacesuit endpoint, inbound listener, VPN, user-managed public DNS record,
NAT or port-forward configuration, webhook receiver, or Spacesuit-hosted OAuth
redirect service. Ordinary outbound DNS resolution and outbound TCP 443 access
to Slack endpoints are required. The shipped manifest SHALL declare exactly
the bot-token scopes `groups:history`, `app_mentions:read`, `chat:write`,
`files:read`, `files:write`, `groups:read`, and `groups:write`; the app-level token SHALL have exactly
`connections:write`; and v1 SHALL request no user-token scope. Provider
credentials and provider file acquisition SHALL remain inside the Hub. Before becoming
online, and again after credential replacement, the adapter SHALL prove exact
set equality from the manifest and Slack-reported granted-scope metadata. A
missing, additional, or unprovable scope SHALL fail closed before local
registration, route attachment, history reads, file transfer, or command
dispatch.

Slack interactivity SHALL travel over the same outbound Socket Mode connection
without a public request URL. Project-channel registration SHALL be an explicit
local owner operation; Slack messages SHALL never perform a pair or bind
ceremony. Approval and interrupt buttons plus question and
steer modals SHALL be created only from fixed Hub templates with signed
opaque correlations for the current pending app-server request or exact active
turn. The adapter SHALL accept only the exact route owner's provider-signed
interaction and SHALL reject ordinary
text, model-authored blocks/actions, stale or replayed correlations, and any
response that does not resolve to the immutable provider installation,
channel, conversation, provider attachment, project, environment generation,
Codex thread, request or turn, plan, fence, and expiry. A `status` action SHALL
present the exact Codex status for that attached thread; provider, Hub, session,
Controller, and enforcement health SHALL remain separately labeled operational
detail.

Ordinary final replies within the accepted normalized text bound SHALL show
the complete original answer in the attached conversation. Slack SHALL own
Markdown interpretation. A source part containing neither raw `<@` nor raw
`<!` SHALL be supplied unchanged to native Slack Markdown. Ordinary answers
that fit one such part SHALL retain readable native headings, lists, code,
tables and links. A source part containing either raw sequence SHALL instead
be presented in explicitly labeled native `plain_text` sections, preserving
its original characters without interpreting code, escapes or mention syntax.
The label SHALL be separate from the original source.

Only actual native payload limits may require consecutive source parts.
Splitting SHALL be mechanical at paragraph, line, word or Unicode scalar value
boundaries, preserving every original source character, including whitespace,
and its order. Formatting across message boundaries may differ; the adapter
SHALL NOT reconstruct code fences, table headers, link definitions or other
Markdown structure. This policy SHALL add no parser, dependency, source cap,
store, reader, summary operation or interface. Model content SHALL create no
Slack mentions or executable controls. Image presentation SHALL reuse verified
result-file authority and SHALL NOT acquire arbitrary images from
model-authored paths or URLs. Durable presentation/job
identities SHALL survive retry and upgrade. Changed rendering SHALL use distinct
deterministic provider-part IDs, never the same deduplication ID for a different
source slice or partition. Provider delivery remains at least once. Delivered SHALL require every
body part and file to complete without provider truncation. The existing
65,536-character normalized final bound remains a separate completeness limit.

Steady-state Socket Mode ingress SHALL be push/event-driven. Radio SHALL NOT
periodically poll Slack history as an event source; bounded history reads occur
only for reconnect/gap reconciliation after a pushed delivery boundary. One
Socket Mode connection SHALL remain available for as long as Radio runs,
including when no environment exists. With no registered environment or
retained lifecycle profile, that connection SHALL cause no history read,
environment-session, app-server, or Runtime Controller call. A registered but
unavailable retained environment may accept an exact inspect event or, for
default-allow networking, a restart event without idle downstream polling.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Outbound-only contact

```gherkin
Given a locally registered workspace-local Slack app and valid Hub-only credentials
When the Radio Hub starts
Then it opens outbound TLS connections to Slack for Socket Mode events and Web API operations
And listener inspection finds no public or LAN-bound Radio endpoint
And traffic inspection finds only ordinary DNS resolution plus outbound TCP 443 to the declared Slack endpoint set
```

### AC-2: Provider retry and acknowledgement

```gherkin
Given Slack delivers an event envelope more than once
When the adapter receives each delivery
Then it durably records the immutable event body identity and attachment-intent metadata before acknowledgement
And it acknowledges a live Socket Mode delivery within the provider deadline without waiting for attachment bytes
And it stages and validates attachments asynchronously before emitting a complete normalized envelope
And the Radio core dispatches at most one agent-side command
```

### AC-3: Reconnect and retention gap

```gherkin
Given the Hub reconnects after a Socket Mode outage
When history reconciliation can recover events after the stored watermark
Then eligible original owner messages resume in provider order
But when Slack retention cannot fill a gap Radio reports degraded reconciliation and executes no ambiguous message
```

### AC-3a: Push-driven idle operation

```gherkin
Given no registered environment or retained lifecycle profile remains
When no Slack event is pushed
Then the Hub keeps its one push-driven Socket Mode connection available
And performs no provider-history environment-session app-server or Runtime Controller operation

Given one registered retained environment is unavailable
And Socket Mode remains connected so its owner can inspect it or restart it when it uses default-allow networking
When no Slack event is pushed
Then Radio performs no provider-history read
And performs no environment-session app-server or Runtime Controller operation
```

### AC-4: Exact least-privilege scopes

```gherkin
Given the shipped Slack manifest and provider-reported grants for both Hub-only tokens
When Radio validates the v1 Slack installation
Then the app-level scope set equals exactly {connections:write}
And the bot-token scope set equals exactly {groups:history, groups:read, groups:write, app_mentions:read, chat:write, files:read, files:write}
And no user-token scope is declared
But when either set is missing a member, has an additional member, or cannot be proven Radio remains unauthorized and performs no Radio action
```

### AC-5: Hub-authored native interaction

```gherkin
Given one native app-server approval or G8R-qualified requestUserInput request is pending
When the Hub presents fixed Block Kit actions or a modal in the attached conversation
Then the interaction carries a signed opaque correlation and no model-authored action identifier
And only the exact route owner's Slack-signed response can produce the normalized pending-request action

Given a forged replayed expired wrong-owner wrong-thread or wrong-fence interaction
When the adapter or Hub validates it
Then it is rejected visibly and no app-server response is sent

Given one exact Codex turn is active in the attached thread
When the owner selects the fixed Steer or Interrupt control
Then the signed single-use interaction resolves only that active turn and journal fence
And steer collects bounded text in a Hub-authored modal while interrupt accepts no caller text
And stale forged replayed wrong-owner or terminal-turn controls perform no Codex action
```

### AC-6: Natural conversation routing and exact status

```gherkin
Given the owner locally registered a Slack project channel with more than one immutable provider attachment
When the owner starts a root conversation replies in an attached conversation or requests status
Then no Slack pairing or binding message is required
And each event routes only through its stored provider attachment
And status returns the exact Codex status for that attachment's thread
And Hub or provider health is not substituted for Codex status
```

### AC-7: Complete replies through native Slack presentation

```gherkin
Given original final text fits the accepted normalized bound and any result files are authorized
When the adapter publishes the answer in the attached conversation
Then Slack interprets unchanged source parts that contain neither raw <@ nor raw <!
And ordinary answers that fit one native Markdown part retain readable headings lists code tables and links
And every source part containing raw <@ or raw <! is explicitly labeled and shown as original native plain_text
And every original source character is present in order with mechanical splits only when actual native payload limits require
And formatting may differ across message boundaries without Markdown reconstruction or source omission
And authorized images/files remain available through the existing native file path
And model content creates no mentions executable controls or arbitrary image acquisition
And retries and upgrades preserve durable identities without reusing a provider-part deduplication ID for a different source slice or partition
And Delivered requires every body part and file to complete without provider truncation
```

## Data requirements

- Inputs: app-level and bot Hub-secret handles, immutable Slack IDs, event
  envelopes, thread history, private file references, rate-limit responses, and
  retention facts.
- Outputs: durable adapter-private ingress records, live-envelope
  acknowledgements, complete normalized provider envelopes, history watermark,
  Hub-authored pending-request and active-turn presentations, normalized
  signed interaction responses, Hub-selected result-attachment post/file
  receipts, and connection
  health. Every result attachment originates as a verified direct regular file
  under the fixed system-owned per-job Radio result-drop root and is published
  only to the exact attached conversation; no alternate or caller-selected root is
  accepted.
- Validation rules: credentials remain Hub-only; private file downloads use
  authenticated Hub requests; bot echoes, edits, deletions, reactions, shared
  principals, and pre-registration backlog never become commands; raw Block Kit and
  interaction signatures remain adapter-private.

## Error handling

- Respect `Retry-After`, use bounded exponential reconnect backoff with jitter,
  and coalesce progress rather than retrying unbounded posts.
- Token revocation closes the provider route and blocks dispatch without
  affecting the local environment or local Codex TUI.
- Missing, broader, or unprovable app-level or bot-token scope grants set the
  provider state to `unauthorized`; Radio does not silently continue with a
  partial or overprivileged installation.

## Edge cases to test

1. Socket URL rotation and connection overlap.
2. A long connected idle interval after the final environment/profile removal
   with I/O spies on provider history, agent sessions, app-server, and
   Controller; plus the same interval for an unavailable retained environment.
3. Acknowledgement response lost after durable persistence, plus crash during
   asynchronous attachment acquisition after acknowledgement.
4. Message edit/delete after execution.
5. Bot removal, channel archive, rate limit, or expired file URL.
6. Each required scope removed in turn, each token given one additional scope,
   a user-token scope declared, and provider scope metadata omitted.
7. Model output mimics a button, a correlation is forged/replayed, or the
   unbound user submits a valid-looking modal.

## Observability evidence

- Sanitized DNS/network and listener facts, exact-scope equality results,
  provider-deadline persisted-before-ack timing, post-ack attachment crash
  points, interactive signature/correlation/replay results, fixed-template
  proof, bounded counters/state transitions, rate-limit traces, and no-token
  scans. Correlation uses evidence-scoped keyed pseudonyms. Logs and evidence
  contain no raw provider IDs, unkeyed hashes, content or attachment digests,
  filenames, prompts, responses, attachment/result bytes, or other user bytes.

## Open questions

- None.
