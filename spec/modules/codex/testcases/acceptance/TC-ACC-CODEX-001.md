---
id: TC-ACC-CODEX-001
aliases: []
type: testcase
title: Prove staged remote control of one containerized Codex thread
status: draft
module: codex
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-29'
level: acceptance
verifies:
- FR-CODEX-002-REMOTE
- FR-CODEX-005-TRANSPORT
- FR-CODEX-006-CONTROL
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-007
- NFR-PLATFORM-OPS-004
spec_refs: [SPEC-CODEX-001-SESSION, SPEC-CODEX-002-CONTROL]
use_case_refs: [UC-OPEN-001, UC-RADIO-001]
automated_by: []
---

# TC-ACC-CODEX-001: Prove staged remote control of one containerized Codex thread

## Preconditions

- One manifest freezes exact source, CLI/app-server binaries, Desktop build,
  image, workspace, host, runtime, and credentials.
- One disposable container contains a random container-only nonce; a separate
  host-only canary detects fallback.
- Temporary SSH and protocol paths bind to host loopback only.
- The client host is native Windows 10 x64; the app-server target is Linux.

## F-1: CLI Remote

1. Start the official in-container app-server and authenticated loopback path.
2. Forward `initialize` unchanged. Combine the locally known Windows client
   platform with the returned server `platformFamily` and `platformOs`; record
   versions only as evidence, never as the activation gate.
3. For each source/schema-qualified path location exercised by this check,
   translate only when the observed absolute-path syntax belongs to the sender
   and an explicit bidirectional root map covers it. Pass compatible path
   values and every non-path field unchanged.
4. Connect the unmodified native `codex --remote` client. Start a thread, read
   the nonce, create a harmless container file, disconnect, reconnect/resume
   that thread, and perform a follow-up container operation.
5. Verify the operations independently through the container engine. Verify
   path-looking canaries in prompt, command, tool input/output, and error text
   are unchanged; an unmapped required path fails visibly before unsafe use.
6. Break the path and verify visible failure without host execution.

## F-2: ordinary Desktop SSH

1. Verify noninteractive key SSH terminates in the container and its login
   shell finds the exact remote `codex` and auth state.
2. Connect through Desktop's built-in SSH UI with its ordinary bootstrap and
   unmodified upstream proxy path first. Insert the bounded shim at the
   app-server socket only if the same handshake/content rule selects it.
3. Complete and independently verify the nonce/file operation.
4. Disconnect, reconnect, and complete a second container operation.
5. Verify no selected turn/tool ran on the host.

## F-3: minimal Radio

1. From the installation-scoped Hub, authenticate the bounded native Rust
   client to the selected environment session and connect through that session
   to the existing official app-server.
2. Prove initialize, thread start/resume, and correlated progress/final with
   real turns.
3. Through that Hub client, steer an active turn and interrupt a second active
   turn. Confirm from tagged source/schema that these are the native app-server
   operations available through the authenticated session. Record
   separately whether a detached background terminal requires its explicit
   stop operation after the turn is interrupted.
4. Verify the container nonce/file side effect, exact environment/session and
   app-server generations, absence of a public or unauthenticated endpoint,
   and absence of host fallback.

Slack Socket Mode/Web API qualification is deferred to WP-020/G8R and is not an
acceptance condition of this testcase.

## F-4: CLI/Radio same server and thread

1. Start one official app-server at the controlled Unix socket; record PID,
   start time, and process generation.
2. Through CLI Remote and the same conditional shim, create one thread and a unique container-side result;
   record the opaque thread reference and disconnect.
3. Through the Hub's authenticated environment session, resume that exact
   reference and perform a dependent follow-up operation.
4. Verify unchanged PID/generation/thread, one app-server process, no transcript
   replay, and no host fallback.

## F-5: Desktop same server and thread

1. Run only after F-1 through F-4 pass and keep the F-4 server running.
2. Expose `CODEX_SSH_SKIP_APP_SERVER_BOOT=true` to the remote login shell and
   verify the server is at Desktop's expected Unix socket.
3. Connect through Desktop's built-in SSH UI and official proxy; select and
   resume the exact F-4 thread. Use the shim only if the handshake/content rule
   selects it; `sshd` remains ordinary transport.
4. Perform a dependent container operation, disconnect, reconnect, and inspect
   again.
5. Verify unchanged PID/generation/thread and exactly one app-server. Any
   wrapper, forced command, second server, or new thread fails.

## Expected result and evidence

All five checks pass in order. A connection-only result fails. One concise
secret-free report records frozen identities, literal commands/manual actions,
per-check observations, process/thread continuity, shim translated/pass-through
field counts and negative verdicts, host-fallback negatives, and cleanup. It
retains no raw frame or value. No raw content, credential, binary, cache, schema
dump, screenshot, video, corpus, or reusable verifier is retained.
