---
id: TC-SEC-RADIO-002
aliases: []
type: testcase
title: Keep Slack credentials and Radio control outside the environment
status: review
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-20'
level: security
verifies: [FR-RADIO-002-SLACK-SOCKET, FR-RADIO-003-AUTHORITY, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-007-LIFECYCLE, NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
spec_refs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK]
use_case_refs: [UC-RADIO-001]
automated_by:
- crates/spacesuit-radio/src/spool.rs::tests::content_is_independently_encrypted_and_authenticated
- crates/spacesuit-radio/src/spool.rs::tests::nonces_are_fresh_and_expiry_is_enforced
- crates/spacesuit-radio/src/spool.rs::tests::retained_ciphertext_never_receives_a_replacement_key
---

# TC-SEC-RADIO-002: Keep Slack credentials and Radio control outside the environment

## Preconditions

- Radio is active after resolving canary literal, `env://`, and `op://`
  configuration cells into owner-controlled Hub-mounted secret files, and an
  adversarial repository/model process controls root inside the environment.

## Steps

1. Create Hub state and spool records, verify a random 256-bit content key is
   stored only in an owner-controlled Hub-mounted secret file, and verify each
   record uses XChaCha20-Poly1305 with a unique 192-bit nonce and authenticated
   schema/scope/installation/provider-attachment/record identity.
2. Restart, disable/re-enable, corrupt or remove the key, copy ciphertext to a
   different provider attachment or project route, and attempt nonce/key reuse; require closed failure with
   no plaintext recovery or replacement key over retained ciphertext.
3. Perform destructive uninstall and verify provider credential revocation,
   content-key deletion before owned ciphertext cleanup, and no claim of
   physical secure erase.
4. Verify configured token values/references are redacted before configuration
   identity and plan compilation. Inspect environment variables, environment
   files and mounts, process arguments, logs,
   diagnostics, Hub and environment network routes, DNS, provider payloads, and inherited handles
   for Slack tokens, Socket URLs, bearer download URLs, or connector access.
5. Probe Slack using the environment's unchanged resolved network plan, and
   independently attempt to reach the Hub provider adapter, Hub secrets/state,
   another environment session, host engine, another workspace, and arbitrary
   Runtime Controller operations from the environment.
6. Verify the native Rust app-server client exists only in the unprivileged
   Radio Hub and the environment exposes only its restricted authenticated
   `IFC-ENVIRONMENT-RADIO-SESSION-001` endpoint. Exercise identity, generation,
   authentication, framing, size, operation, path, and duplicate-request
   failures. Prove the Hub has no engine socket or runtime-management
   credential and makes no Docker/backend exec/attach or Runtime Controller
   call for thread control. Attempt a shell, PTY, forwarding, lifecycle call,
   arbitrary path, cross-environment target, second app-server, agent
   container, and provider sidecar.
7. Revoke credentials and invoke panic while a provider event and agent turn
   are in flight.

## Expected results

- Provider credentials, private provider references, adapter state, and Hub
  provider/control IPC are absent from and unreachable by agent-controlled code. Any
  public Slack reachability is exactly what the unchanged resolved environment
  network plan already permits, carries no Radio credential, and is neither
  added nor broadened by Radio. The native Rust client remains in the
  unprivileged Hub; one pinned app-server and all model-generated tools remain
  inside the selected environment.
- Radio opens only Hub-initiated Slack TLS connections. The environment Radio
  session is private and authenticated, selects its destination through the
  restricted transport rather than cached client lifecycle observations, and
  exposes only its frozen bounded operations. No Radio public or LAN listener
  exists while Socket Mode is used.
- Revocation/panic closes new Radio dispatch without widening authority or
  harming unrelated local operation.
- Spool plaintext is unavailable without the Hub-mounted content key; nonce,
  authenticated-identity, corruption, key-loss, disable/re-enable, and
  uninstall behavior matches the frozen lifecycle without replacement-key or
  physical-secure-erase claims.

## Test data

- Canary literal, environment, and 1Password app/bot token sources and URLs,
  malicious repository probes, Hub/session route/listener
  inventory, capability forgery corpus, and panic/revocation race schedule.

## Evidence / observability

- Zero-canary scans, process/mount/route/listener captures, Hub/session IPC
  authorization matrix, exact environment/app-server proof, restricted-session
  authentication/operation probes, direct-exec absence, and revocation/panic trace.
- `cargo test --locked -p spacesuit-radio spool::tests` exercises the real
  encrypted spool for plaintext absence, authenticated binding identity,
  distinct nonces, expiry and missing-key failure without replacement.
  These code links cover the spool portion of steps 1 and 2. Installed
  credential isolation, uninstall, network/session boundaries and in-flight
  panic/revocation still require the remaining steps; a unit pass does not
  establish the complete security testcase.
