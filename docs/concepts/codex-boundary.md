# Codex boundary

Spacesuit uses an official native Codex client with the official app-server
baked into the selected environment image. It supplies the execution boundary
around them without becoming a replacement client, authentication service,
model gateway, or private protocol implementation.

## Image-owned runtime and compatible clients

Verified image metadata supplies the initial Linux Codex runtime. Managed
updates can install a newer verified official standalone package in the same
container without rebuilding the image. The active package metadata records
its release, digest and architecture.

`spacesuit launch --connect` discovers the official native Codex client
already installed through the user's normal Windows or macOS channel.
Spacesuit records the independently observed client and server identities, but
equal version strings are neither required nor sufficient. Upstream
initialization and the required Spacesuit operation set determine whether the
combination is compatible.

Connection preserves the native configuration home and platform bootstrap
environment. The first executable on PATH is inspected with a bounded version
probe; a failed probe is reported separately from an absent executable.

With `agents.codex.auto_update` enabled, the Controller prepares a newer official
stable Codex package in the background. Ordinary launch performs no release
lookup. Live activation prepares an inactive package and waits for a configurable
idle interval, defaulting to one minute, before requesting graceful shutdown.
Known activity and uncertain observations defer the swap. Independent requests
can race it and require recovery; Spacesuit never escalates the shutdown.
An update notice is retained in the existing thread after service recovery.
The `on-start` alternative consumes the cached package at an admitted start.
Reconnect checks
the active runtime directly; it does not scan workspace changes or require
the original image's Codex version. Native clients stay current through their
normal platform update channel.

## Transport

Exactly one pinned official app-server runs inside the primary container of the
selected environment. Radio and other controller-owned operations launch it
through backend exec/attach and use its standard input and output directly.
That path creates no TCP listener and does not depend on official Codex Remote.

When the owner requests official Codex Remote, Spacesuit enables the upstream
app-server WebSocket through a controller-owned authenticated backend raw
tunnel and exposes one high-entropy endpoint only on host loopback. This is not
a container port publication or general forwarding path. The endpoint and
authentication material are protected controller fields. Project configuration
and pass-through Codex arguments cannot replace them, bind them publicly, or
redirect execution to a host-side app-server.

The native Rust controller implements only the accepted public app-server
request and event contract needed for Radio, lifecycle, and handoff. Unknown
methods, fields, requests, or capability changes fail closed. Prompts, model
output, tool payloads, and raw app-server frames are never copied into
controller logs, diagnostics, or evidence.

No environment-side Spacesuit driver, Python or TypeScript SDK, second
app-server, second agent container, TUI/PTY driver, or host-side Codex fallback
participates.

## Where tools run

The following execute inside the selected environment:

- direct shell commands and shell escapes;
- MCP servers started for the project;
- hooks, skills, and project instructions;
- Git, file search, builds, tests, browsers, and infrastructure clients;
- the official Codex app-server, subagents, and their direct tools; and
- other processes launched by those tools.

Host executables are not a fallback. Host resources are reachable only through
their configured projections or capabilities.

## Native interaction

Official Codex Remote owns the full-fidelity terminal experience. Spacesuit
preserves new and resumed threads, forks, reconnect, interruption, concurrent
sessions, approvals, questions, attachments, slash commands, status lines,
MCP, skills, hooks, Git, search, and subagents to the extent the accepted exact
client/runtime combination exposes them through its supported Remote and
app-server surfaces.

The native CLI can otherwise wait for host-configured MCP servers that are
absent from the environment. Before connecting, Spacesuit uses a bounded
`codex -c features.plugins=false mcp list --json` inspection to identify those
configuration entries. Plugin contributions are excluded only from this
inspection because they do not belong to the native TUI's configured startup
expectations. An invocation-only override disables the host expectations;
saved settings and the environment's MCP servers stay unchanged. Upstream
[Remote configuration handling](https://github.com/openai/codex/blob/rust-v0.153.4/codex-rs/tui/src/app_server_session.rs#L1704-L1773)
does not forward these MCP overrides to thread start, resume, or fork.
Inspection has a ten-second deadline and a one-MiB aggregate output limit;
only enabled names are used, captured buffers are cleared, and failure blocks
connection without displaying configuration contents.

Clipboard images, dragged files, and path attachments use the official native
client behavior. When the client transfers attachment bytes through the
official connection, Spacesuit treats those bytes as private session data; it
does not create a general host mount or copy them into controller logs. The
complete attachment and terminal-resize corpus is qualified for every supported
native-client/Linux-runtime combination. A combination whose attachment behavior requires
an unconfigured host path or a host-side tool is incompatible rather than
quietly reduced.

Unknown Codex arguments pass through byte-for-byte unless they conflict with a
protected endpoint/cwd field or a documented compatibility rule.
Spacesuit does not grow a second parser for the Codex command surface.

## Headless interaction

Headless execution preserves prompt argument, prompt file, or stdin input;
upstream event order; final output; stdout/stderr meaning; cancellation;
timeout; signal handling; and the observed child exit status.

JSON and JSONL wrappers add stable operation metadata without interpreting
model content. Buffer size, retained bytes, retention time, and consumer-stall
limits are explicit. If backpressure cannot be handled without dropping or
reordering events, Spacesuit terminates the run with a distinct bounded
backpressure outcome.

## Radio interaction

The Radio Hub controller talks to the verified official app-server through the
private environment session registered by `spacesuit launch`. It starts or
resumes the attached thread, streams bounded progress and final output, and
invokes accepted steering and interruption methods. Native inner approval is a
required G1R capability and stays inside the frozen outer plan. Experimental
`requestUserInput` questions are represented only when the image-owned app-server
advertises the operation and its G1R fixtures pass. With Remote disabled, this
uses the app-server standard-input/output transport and opens no listener.

The trusted Radio Hub holds Slack credentials and outer authority;
the app-server holds neither. Spacesuit does not rebuild session context from
Slack history. It translates authenticated Radio actions only into the closed,
versioned public app-server operations accepted for that exact release.

## Same-thread handoff

One Hub attachment maps the Slack provider thread to one canonical app-server
thread. Official Codex clients and Radio can attach to that exact thread at any
time. No prompt replay, transcript import, or conversation fork is used for
continuation.

Spacesuit never requires a prior-client disconnect or rejects an attachment
only because another client is connected, a turn is active, or an app-server
request is pending. The Radio fence serializes Radio mutations and rejects
stale Radio controls; it does not enumerate, evict, or exclude official
clients. Upstream may retain both connections or cleanly displace an earlier
client. A displaced client can later reconnect to the same thread. Simultaneous
client presence is not guaranteed, and continuation never creates a second
conversation.

## Failure behavior

- A corrupt or unverifiable artifact is discarded and never executed.
- A compatibility mismatch does not download or retry another client or
  runtime silently.
- Ordinary transport loss may reconnect the same app-server and thread.
- Radio-only recovery never creates a Remote listener, and Remote loss does not
  destroy the canonical app-server thread.
- Losing sight of the Controller or its inspection keeps the same app-server,
  thread, and authenticated reconnect available. Observed protection drift
  disconnects immediately and blocks reconnect until the unchanged plan and
  installed state are verified again.
- Authentication rejection remains official Codex behavior; Spacesuit owns
  only safe one-way delivery of the host authentication snapshot.

Controller logs contain release keys, public error codes, digests, process
states, and timing metadata, not prompts, model payloads, auth values, or
app-server frames.

See [authentication and Git](../guides/auth-and-git.md),
[headless use and independent environments](../guides/headless-and-pools.md),
[machine output](../reference/machine-output.md), and [Radio](radio.md).
