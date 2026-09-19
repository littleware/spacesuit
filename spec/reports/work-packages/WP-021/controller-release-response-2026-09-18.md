# Native Controller release response and Slack qualification

The native launch decoder omitted the existing successful `Released` response.
The Controller completed the request and exited successfully, but the native
adapter returned `OPS_BACKEND_FAILURE` before starting the app-server. This is
a T013 implementation correction under the existing Controller contract; no
wire variant, authority, dependency, state field or gate is added.

The decoder now classifies every administrative response exhaustively and
checks it against the supervised process result. Future enum additions must
be classified explicitly. Existing frame bounds, deserialization and failure
handling remain in force.

## Automated evidence

Implementation revision: `f388f1d0989748f23b48f668700d5dbb16a1ebbd`.

- The new `controller_admin_accepts_successful_environment_release` regression
  failed with `OPS_BACKEND_FAILURE` before the correction, then passed. It
  verifies the returned identities and rejects a nonzero exit or timeout.
- `cargo test --locked --package spacesuit-provider-docker --lib
  radio_system::tests -- --nocapture`: 18 passed. A second regression preserves
  typed process failures and rejects a failure response paired with exit zero.
- `cargo fmt --all -- --check` and
  `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  passed.
- `cargo test --locked --workspace --all-features`: 974 passed, zero failed,
  16 explicitly ignored external-runtime cases.
- `cargo build --locked --release --package spacesuit-cli --bin spacesuit`
  passed on native Windows. The executable reports the implementation revision.

## Native and live Slack evidence

The fixed native CLI retried the existing task-owned qualification project
with `launch --project <fixture> --format json` on Docker Desktop
`desktop-linux`. It retained the same container, environment generation and
app-server identity, started Codex 0.155.0 and reported environment and Radio
Ready. The exact local images are recorded in the preceding
[hardened Hub result](hardened-hub-2026-09-18.md); the development base is
`sha256:7698a9558f1e883e9d2f1b2442b8e492903bd14a6d1a5864fd942038a9ba0463`.

In the automatically created private project channel, an ordinary owner
message produced a completed response and a text-file attachment whose Slack
preview contained the requested synthetic bytes. A follow-up in the same
Slack thread wrote `/workspace/qualification-slack-workspace.txt`. Independent
container inspection verified its exact 15-byte contents and persistence.
These are live ordinary-task, same-thread continuation and outbound text-file
checks, not inbound attachment, mobile, approval or full handover acceptance.

Native `stop --project <fixture-id> --environment <fixture-environment>
--format json` succeeded and inspection confirmed the same container stopped.
Subsequent launch returned environment and Radio Ready with app-server
generation advancing from 1 to 2. Independent inspection confirmed the
workspace file retained its exact contents.
A subsequent reply in the original Slack thread completed successfully and
reported the same unchanged file contents after the restart.

The first corrected launch still reported remote lifecycle unavailable with
`OPS_PROVIDER_CONTRACT_MISMATCH`. The Controller retained an earlier uncertain
Fresh creation, and its existing pending-creation guard prevents ordinary
profile import. The matching native worker and refreshed Slack Retry admitted
attempt 3 of that same creation; its source checkpoint step failed before
app-server startup and returned Uncertain. The existing container and recovery
records remain intact. The task-owned worker was then stopped after verifying
its executable and start time. The retry limit was not reset or bypassed.

The source checkpoint path currently rejects `WorkspacePreparation::Retained`;
the failed creation already has retained owned compute. This is a separate
recovery defect to investigate and reproduce, not evidence that the decoder
fix completes Fresh recovery. Missing configured SSH files were also observed
on this host, but have not been established as the cause of this checkpoint
failure. Exact creation recovery and lifecycle readiness remain required.
G10 and G9 remain open.
