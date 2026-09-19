---
type: feature-spec
feature_id: '001'
title: Staged containerized Codex remote-control feasibility
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-21'
modules_touched: [platform, codex, radio]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001]
requirements_impacted:
- FR-CODEX-002-REMOTE
- FR-CODEX-005-TRANSPORT
- FR-CODEX-006-CONTROL
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-007
- NFR-PLATFORM-OPS-004
use_cases_impacted: [UC-OPEN-001, UC-RADIO-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Staged containerized Codex remote-control feasibility

## Decision

WP-001 answers one question: does the exact upstream Codex implementation let
Spacesuit control one containerized Codex through the required CLI, Desktop,
and Radio paths, then let all three sequentially continue one exact thread on
one already-running app-server?

The answer comes from five ordered checks:

1. independent official CLI Remote;
2. independent Codex Desktop SSH;
3. independent minimal native Rust Radio control;
4. CLI/Radio same-app-server and same-thread reuse; and
5. only after checks 1-4 pass, Desktop reuse of that running server and thread.

This is a disposable feasibility decision, not production implementation or
qualification.

The Slack provider round trip is deliberately deferred to the rewritten
WP-020 and G8R. It is not part of G1; production Slack remains owned by WP-020
and G8R.

## Source authority

The exact tagged `openai/codex` source, shipped Desktop bundle, candidate
binaries, and observed behavior are authoritative. Documentation is discovery
material only. Execution freezes and records exact commits, versions, and
hashes.

The upstream source also shows that initialization returns the server
`platformFamily` and `platformOs`, while path-bearing protocol fields are typed
with native Rust path semantics. WP-001 therefore permits one conditional
path-metadata compatibility shim for a native Windows client talking to the
Linux app-server. Client/server versions remain frozen evidence, but they are
not a shim activation allowlist.

Planning traced OpenAI Codex tag `rust-v0.149.0`, commit
`758ef40f50c1a458425c7cfbf1eb12cbc07af0b0`, and installed Desktop build
`26.818.4152.0`. The Desktop bundle performs remote path/version probes,
bootstraps `codex -c features.code_mode_host=true app-server --listen unix://`,
and connects through `exec codex app-server proxy`. Its bootstrap exits early
when `CODEX_SSH_SKIP_APP_SERVER_BOOT=true`; the official proxy then uses the
expected `${CODEX_HOME:-$HOME/.codex}/app-server-control/desktop-ssh-websocket-v0.sock`.
Execution rechecks these facts against the frozen candidate.

## Checks

### F-1 — Official CLI Remote

Run the unmodified native Windows `codex --remote` client through a temporary
authenticated host-loopback path to the official Linux app-server in the
disposable container. The path starts in pass-through mode. It forwards
`initialize` unchanged, combines the locally known client platform with the
server's returned `platformFamily` and `platformOs`, and translates a value
only when the source/schema-qualified JSON-RPC method and JSON pointer identify
path metadata, the value uses the sending platform's absolute-path syntax, and
one explicit bidirectional host/container root map covers it.

Compatible values and all non-path fields pass through unchanged. An unmapped,
ambiguous, or required but unrecognized path fails visibly. The shim never
searches or rewrites arbitrary strings, prompts, model content, commands, tool
input/output, authentication data, or error text. Pass only when one new thread
and one reconnect/resume follow-up perform real container-side operations, one
turn reads a random container-only nonce and creates a harmless container file,
and independent container inspection proves both the app-server and tools ran
there. Path-looking content canaries must remain unchanged. Breaking the path
must fail visibly without host execution.

### F-2 — Ordinary Codex Desktop SSH

Use Desktop's built-in SSH UI with noninteractive key authentication to an SSH
server terminating in the disposable container. Allow the frozen Desktop build
to use its ordinary upstream bootstrap lifecycle and try its unmodified
SSH/proxy path first. If and only if the handshake and a recognized path field
show the same Windows/Linux path mismatch, place the same bounded shim between
the official proxy and app-server socket; do not intercept SSH commands. Pass
only when Desktop opens the container workspace, performs the nonce/file
operation there, disconnects, reconnects, and performs a second container-side
operation. A TCP/SSH handshake or “Connecting” state is not a pass.

### F-3 — Minimal Radio path

Use one disposable native Rust probe only if no upstream client can perform the
check. Against the official app-server, prove initialize, thread start, thread
resume, and correlated progress and final result with real turns. Separately,
use the official Remote CLI against the same tagged app-server to prove native
steer and native turn interruption. Source and generated-schema inspection
must confirm that these are the same stable app-server operations available to
the direct Rust client. No Slack connection, inbound listener, webhook, VPN,
host-side Codex, Python/TypeScript runtime, attachment handling, persistence,
queue, retry engine, or production authorization system is part of this check.

### F-4 — CLI and Radio reuse

Start one official app-server on its controlled Unix socket and record its
process identity. Connect CLI Remote through the authenticated path and its
conditional path-metadata shim, create one exact thread and real tool result,
disconnect it, then have the
Rust probe resume that exact thread and perform a causally dependent follow-up.
Pass only when the app-server process identity and thread reference remain
unchanged and no transcript replay, second app-server, or host fallback occurs.

### F-5 — Desktop joins the existing server and thread

Run only after F-1 through F-4 pass. Keep the F-4 app-server running behind the
Desktop build's expected Unix socket boundary and expose
`CODEX_SSH_SKIP_APP_SERVER_BOOT=true` in the remote login environment. Connect
the frozen Desktop build through its built-in SSH UI and official
`codex app-server proxy`; select and resume the exact F-4 thread and perform a
causally dependent container operation. Disconnect and reconnect once.

Pass only when independent inspection proves the original app-server process
and exact thread remain unchanged and no second app-server appears. `sshd`
must remain an ordinary transport. A `ForceCommand`, shell/codex wrapper,
modified upstream binary, general protocol relay, transcript import, or new
thread fails the check. The bounded path-metadata shim may participate only
when the same handshake/content rule selects it.

## Boundaries and stop rules

- Exactly these five checks, in order; a failed prerequisite stops later checks.
- One frozen candidate and one disposable container fixture.
- No production code and no reusable harness, verifier, evidence store, GUI
  automation, compatibility framework, daemon, sidecar, or general protocol
  proxy.
- Official CLI, Desktop, proxy, and app-server binaries remain unmodified.
- At most one disposable Rust crate, 500 nonblank first-party source lines, and
  five first-party source files for both the conditional path shim and Radio
  probe. Reaching the limit stops work for owner review.
- The shim is inline and ephemeral, has no public listener or durable state,
  retains no frames, and contains only source/schema-qualified path locations
  and explicit root maps needed by the five checks. Activation depends on the
  platform handshake and observed path syntax, never a version allowlist.
- One concise secret-free Markdown report is the only retained result. No raw
  transcript, prompt/answer body, screenshot, video, binary, cache, generated
  schema, fixture corpus, or credential is retained.
- Every created process, endpoint, key, credential copy, file, container,
  image, volume, and network is removed after the verdict.

## Verdict

G1 is `accepted` only if F-1 through F-5 and cleanup all pass. A missing owner
or provider prerequisite is `blocked`; an unsupported or failed required path
is `rejected`. Neither result unlocks dependent implementation, and neither
authorizes more machinery.

G1 proves only topology and control feasibility for the frozen cell. It does
not prove simultaneous control, full Radio behavior, production security,
reliability, performance, release compatibility, or the required platform
matrix. Slack transport qualification is deferred to G8R and production Slack
qualification is deferred to G8R.

## Acceptance evidence

- Direct testcase: `TC-ACC-CODEX-001`.
- Output: one report under `spec/reports/work-packages/WP-001/` and the owner's
  G1 verdict.

## Specification delta

- `HLR-PLATFORM-002`, `FR-CODEX-002-REMOTE`, and the Codex session/control
  specifications now require Desktop's upstream SSH/proxy path to share the
  managed app-server thread.
- Native Windows clients may use one structurally activated, path-metadata-only
  compatibility shim while every official Codex binary remains unmodified.
- The Codex provider contract advances to major version 3 with a Desktop SSH
  transport and Desktop-aware fenced handoff.
- ADR-003 now confines G1 to this five-check feasibility decision; production
  qualification remains in its later gates.
