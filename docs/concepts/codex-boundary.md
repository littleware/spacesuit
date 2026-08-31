# Codex boundary

Spacesuit uses an official native Codex client with the official app-server
baked into the selected environment image. It supplies the execution boundary
around them without becoming a replacement client, authentication service,
model gateway, or private protocol implementation.

## Image-owned runtime and compatible clients

Verified immutable image metadata is the sole authority for the Linux Codex
release, digest, architecture, and protocol/schema identity. Selecting a
different project image selects a different environment Codex release.

`spacesuit connect` discovers the official native Codex client already
installed through the user's normal Windows or macOS channel. Spacesuit records
the independently observed client and server identities, but equal version
strings are neither required nor sufficient. Upstream initialization and the
required Spacesuit operation set determine whether the combination is
compatible.

Ordinary launch and connection perform no Codex release lookup, runtime
installation, native-client download, native-client hashing, or second
native-client cache. Environment Codex updates arrive only through a verified
image update; native clients stay current through their normal platform update
channel. Neither can hot-swap a running thread.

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
thread. Official Codex Remote can attach to that same thread, and Radio can
continue it after the terminal detaches. No prompt replay, transcript import,
or conversation fork is used for handoff.

V1 handoff is cooperative and sequential. The owner disconnects the prior
official client, Spacesuit reads the exact thread and verifies that it has no
active turn or pending app-server request, and the receiving surface resumes
that thread on the same app-server process. The Radio fence serializes Radio
mutations and rejects stale Radio controls; it does not enumerate, evict, or
exclude official clients. Concurrent cross-client control is unsupported, and
handoff never copies a transcript or creates a second conversation.

## Failure behavior

- A corrupt or unverifiable artifact is discarded and never executed.
- A compatibility mismatch does not download or retry another client or
  runtime silently.
- Ordinary transport loss may reconnect the same app-server and thread.
- Radio-only recovery never creates a Remote listener, and Remote loss does not
  destroy the canonical app-server thread.
- Enforcement loss disconnects immediately and blocks reconnect until the
  unchanged plan and denial evidence are verified again.
- Authentication rejection remains official Codex behavior; Spacesuit owns
  only safe one-way delivery of the host authentication snapshot.

Controller logs contain release keys, public error codes, digests, process
states, and timing metadata, not prompts, model payloads, auth values, or
app-server frames.

See [authentication and Git](../guides/auth-and-git.md),
[headless use and independent environments](../guides/headless-and-pools.md),
[machine output](../reference/machine-output.md), and [Radio](radio.md).
