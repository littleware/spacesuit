# Codex integration module

This module owns image-owned Linux Codex identity, installed native-client
discovery, integrity and required-operation compatibility verdicts, Codex
thread identity, native-client and app-server
launch, protected transport supervision, Codex argument passthrough, and
interactive and headless behavior.

One pinned official `codex app-server` runs inside the primary container of the
selected environment. The installation-scoped Radio Hub reaches that existing
app-server only through the environment's private authenticated,
session without lifecycle-generation admission checks. When Remote is enabled, the same app-server exposes
an authenticated WebSocket through a backend raw tunnel published only on host
loopback, and the official native TUI connects with `codex --remote`. Codex
Desktop independently uses its source-qualified built-in SSH and official
proxy path to the same app-server. A bounded native Rust compatibility boundary normalizes
only source/schema-qualified absolute-path metadata when locally known and
negotiated platforms plus observed path syntax select it; version alone is not
the gate, and non-path content remains unchanged. Radio and the TUI use the same Codex thread. A second
app-server, agent container, sidecar, or host harness is not a fallback.

The Radio driver is a native Rust client in the unprivileged Radio Hub. Only
the authenticated session endpoint, pinned app-server, and model-generated
tools run in the selected environment; the session is not a general shell,
forwarder, or lifecycle API. The Hub has no runtime-engine credential, project
mount, or Runtime Controller authority. The client
uses types generated from the exact official Codex schema accepted by G1R and
has no Python or TypeScript SDK dependency. It exposes only the normalized
Radio driver contract, including native steer, interrupt, inner approvals, and
capability-gated `requestUserInput`. It does not replace or drive the TUI, act
as a general protocol proxy, or expose, persist, replay, or arbitrarily rewrite
raw app-server frames.

Codex thread state and the bounded Hub journal are authoritative. Slack is a
projection and never reconstructs a thread or proves execution. The native
CLI, Codex Desktop, Codex Remote, and Radio may connect to the same app-server
and thread without Spacesuit coordination, a prior disconnect, or a handoff
ceremony. Spacesuit does not track client presence or use it as an admission
input. Upstream may keep clients connected concurrently or cleanly displace an
existing client; a displaced client can later reconnect to the same
authoritative thread. Documented app-server state and methods arbitrate active turns, pending
server requests, and stale controls. A positive Radio-local fence rejects stale
Radio commands, events, signed interactions, and recovery; it does not govern
an official client.

The module provides image-identity, client/runtime compatibility, thread, transport,
uncoordinated client attachment, headless-run, and event contracts under
`spec/system/interfaces/codex/`. It consumes opaque authentication and backend
handles from their owning modules and never downloads, replaces, or mutates a
global Codex executable or acquires credentials.
