---
id: HLR-PLATFORM-002
aliases: []
type: hlr
title: Preserve official Codex CLI and Desktop experiences with one environment app-server
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-07-20'
updated: '2026-10-20'
---

# HLR-PLATFORM-002: Preserve official Codex CLI and Desktop experiences with one environment app-server

## Outcome

Developers retain the official native Codex terminal experience and Codex
Desktop's upstream SSH experience while one official matching app-server runs
inside the environment. Spacesuit coordinates only source-qualified official
behavior, so upstream Codex features remain Codex-owned and no replacement
client or general application-protocol implementation is required.

## Scope

- In scope: interactive and headless operation, authentication, conversations,
  approvals, attachments, terminal behavior, skills, instructions, MCP,
  hooks, shell actions, file search, and subagents provided by the selected
  official release.
- In scope: one exact Linux release baked into verified image metadata and the
  official native Windows/macOS client installed through the developer's
  normal platform channel. Spacesuit records both observed identities and
  determines compatibility from initialization plus required behavior, so
  compatible pairs may have different observed release strings.
- In scope: Codex Desktop's exact installed SSH lifecycle, an SSH endpoint
  terminating in the selected environment, its official `app-server proxy`,
  source-qualified suppression of Desktop's second-server bootstrap, and
  connection to the same app-server thread used by CLI and Radio without a
  Spacesuit-required prior disconnect. Upstream may retain both connections or
  cleanly displace one; a displaced client can reconnect to the exact thread.
- In scope: one native Rust, path-metadata-only compatibility shim when the
  locally known client platform, app-server initialization response, and a
  source/schema-qualified path value prove native Windows/Linux translation is
  required. Version identity is diagnostic, not the activation rule.
- Out of scope: a replacement TUI, model transport, account flow, attachment
  protocol, general application-protocol proxy, arbitrary content rewriting,
  or modified Codex binary.

## Success metrics

- G1 passes the five ordered feasibility checks in `TC-ACC-CODEX-001` in one
  frozen cell with unmodified official binaries and the exact Desktop build.
- Later production gates pass the complete ratified scenario set on every
  required host/runtime cell.
- Mixed, unverifiable, unavailable, or incompatible pairs fail before a
  session starts.
- Cross-platform path normalization changes only recognized path metadata;
  compatible traffic and non-path content remain unchanged, and unsafe or
  unmapped required paths fail closed.
- Publishing a release never changes a serving process. Controller-owned
  activation may advance its successor at the owner-selected update boundary,
  preserving the existing task and independently verified client compatibility.
  The best-effort idle policy may interrupt independent work racing with restart;
  it must restore the task and expose uncertain outcomes without blind replay.

## Stakeholders

- Developers who expect current official Codex behavior.
- Maintainers validating frequent upstream Codex releases.

## High-level acceptance criteria

```gherkin
Given a supported host with an installed official native client and a verified image-owned Codex identity
When Spacesuit starts a session
Then it launches that unmodified native client and the exact verified image app-server/runtime
And initialization plus required operations establish their compatibility
And a release difference alone neither rejects the connection nor selects translation
And all harness-originated tools run in the environment
And loss of the environment disconnects visibly without a host fallback

Given CLI or Radio is connected to one environment app-server and exact thread
When Codex Desktop connects through its built-in SSH flow without a prior disconnect
Then its official app-server proxy attaches to the already-running environment app-server
And Spacesuit does not block Desktop because another client is present
And upstream may retain both connections or cleanly displace the earlier one
And every displaced client can reconnect to the exact thread without a second server command interceptor or host fallback
```

## Notes / assumptions

- Production implementation remains blocked until the complete G1 proof
  accepts the official remote topology.
- Image-update discovery is outside the ordinary launch and native-connect critical paths;
  a locally verified image and installed native client remain usable during a
  release-discovery outage.
