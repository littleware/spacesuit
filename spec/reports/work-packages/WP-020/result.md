# WP-020 implementation result

Current status (September 24): WP-021 supersedes the native Radio topology
described by this original implementation report. Its installed Hub and
physical Mac evidence, and the remaining shared acceptance cells, are
reconciled in the [release checkpoint](../WP-017/status-checkpoint-2026-09-24.md#a--reconciled-evidence).
G8R remains unaccepted; do not duplicate WP-021 qualification as separate work.

Result: production first cut merged; G8R is not asserted

WP-020's production first cut is squash-merged as `0c02b73` through
[PR 25](https://github.com/spacesuitdev/spacesuit/pull/25). Its conversational
Slack-control increment is squash-merged as `4546550` through
[PR 30](https://github.com/spacesuitdev/spacesuit/pull/30). Its bounded provider-
retry correction is squash-merged as `5366b89` through
[PR 33](https://github.com/spacesuitdev/spacesuit/pull/33). Its initial-connection
recovery and provider-health correction is squash-merged as `9b33756` through
[PR 34](https://github.com/spacesuitdev/spacesuit/pull/34). Its configuration-owned
credential-resolution correction is squash-merged as `3d251c8` through
[PR 35](https://github.com/spacesuitdev/spacesuit/pull/35). Its accepted-plan
service-recovery correction is squash-merged as `effe32f` through
[PR 54](https://github.com/spacesuitdev/spacesuit/pull/54).

## Proven now

- The 2026-08-26 project-configuration correction retains Radio as an opt-in
  capability of `.devcontainer/spacesuit.yaml`. Focused requalification passed
  all 67 `spacesuit-radio` tests and all 10 CLI Radio tests against the current
  worktree; no Slack credential was resolved and no external provider state was
  mutated by this replay.

- The 2026-08-29 project-workflow branch passed a fresh native Windows 10 live
  Slack requalification. Radio paired the expected owner and private channel,
  bound the current `spacesuit` project and ready environment, and reported an
  online provider with healthy enforcement and open admission. A terminal-using
  turn verified `/workspace/Cargo.toml` and delivered `RADIO-PRODUCT-DONE` while
  Slack showed the configured model/Codex/workspace statusline and fixed Steer
  and Interrupt controls. The same thread then delivered
  `RADIO-SAME-THREAD-DONE`. After a complete controller stop/start, Radio
  restored the same binding and app-server generation and that same Slack
  thread delivered `RADIO-RESTART-DONE`. The final state was idle with zero
  queued jobs and zero pending deliveries.

- One opt-in native Rust user controller implements the provider-neutral Radio
  state machine, strict Slack Socket Mode/Web API adapter, native app-server
  driver, bounded attachments and results, local lifecycle, and redacted
  status. Radio remains absent by omission and ordinary Spacesuit use remains
  daemonless.
- The controller binds one owner, provider thread, project, environment,
  resolved-plan fingerprint, app-server generation, Codex thread, and fenced
  writer lease. The environment contains one official app-server and all model
  tools, but no Slack credential, Radio state mount, Spacesuit driver, public
  listener, published port, second app-server, sidecar, Python SDK, or
  TypeScript SDK.
- Durable persist-before-ack ingress, encrypted TTL spool records, FIFO
  dispatch, stable idempotency, bounded progress, pending-result recovery,
  provider-history reconciliation, plan/generation fencing, and local panic
  passed their focused fault and negative tests.
- A live native-Windows Slack cell passed local setup and pairing, ordinary
  turns, progress/final delivery, same-thread follow-up, status, native steer
  and interrupt, named cancellation, FIFO queueing, panic races, service and
  environment restart, offline history recovery without duplicate work,
  output-injection containment, and disable/re-enable while the ordinary
  environment remained usable.
- A final native Windows 10 self-host cell exposed and closed a real lifecycle
  defect: binding and service startup had independently compiled fresh
  provider observations, so the service correctly rejected the second plan as
  drift. The service currently restores the exact persisted accepted environment and
  revalidates its project, environment, configuration, plan, primary
  container, Docker facts, owned resources, installed Codex pair, and stable
  app-server before reconnecting. Binding, controller, and environment retained
  one identical plan fingerprint. A tool-using Slack turn returned
  `WP020-RESTORE-LIVE-DONE:d9a41dd`; a complete service stop/start retained the
  same binding and Codex thread and returned `WP020-SAME-THREAD-RESTORED`.
  Changing the configuration then caused `RAD_PLAN_DRIFT` before dispatch, and
  restoring the exact configuration recovered the same binding. The test
  binding and its owned state were removed and the development environment was
  returned to its committed configuration.
- A later browser-controlled Slack status round trip used a real app mention
  in the bound thread and received the healthy/open/idle/zero-queue response in
  about one second, confirming the connected-browser test path without a model
  turn.
- A live Windows 10 browser-controlled Slack cell proved the polished active-
  turn surface. Ordinary work showed `Working...` with fixed Steer and
  Interrupt controls and no successful acceptance, acquisition, queue-stage,
  or opaque-job-ID diagnostics. Steer opened the bounded controller modal and
  changed the exact running turn's final marker to `WP020-STEERED-DONE`.
  Interrupt stopped a second exact running turn and produced the official
  interrupted result. Replaying the consumed Interrupt control was visibly
  rejected as stale while Radio remained healthy.
- The live cell exposed and then closed one real adapter defect: two clicks on
  the same controller card had shared the card's message timestamp as their
  logical input identity. Slack's per-action timestamp now supplies the input
  identity while the card timestamp remains in the authenticated content
  digest, so a replay reaches the signed single-use check instead of causing a
  conflicting-redelivery shutdown.
- A real Slack `file_share` passed durable acknowledgement, acquisition across
  controller restart, byte verification, exact-job read-only delivery to the
  existing Codex thread, and final Slack presentation. A deliberately invalid
  image was diagnosed as invalid; a separately generated valid 1-by-1 PNG was
  accepted. After terminal delivery, result, spool, and staging contained zero
  transient files.
- The bounded result root published one controller-selected direct regular
  file and rejected linked and escaping candidates. Model/provider text could
  not select an arbitrary host path or bearer reference.
- Environment and host inspection found no Slack-token pattern in container
  files, mounts, environment, process arguments, logs, or local Radio state;
  no Radio host listener or container publication existed. The environment's
  unchanged network plan could reach public Slack and model endpoints without
  receiving Radio credentials.
- Slack Web API `429` responses now retain and strictly parse bounded numeric
  `Retry-After` guidance instead of losing response headers at the HTTP layer.
  Reconnect and recovery waits use bounded exponential backoff with OS-random
  jitter, honor longer provider guidance as a minimum, and remain responsive
  to stop, panic, and generation changes during long waits. Focused tests cover
  valid and invalid provider guidance, bounds, jitter, reset, and stable error
  typing. A native Windows credential-backed Radio service also passed a fresh
  start/status/stop lifecycle after the correction.
- Initial Slack connection failure now enters the same stop-responsive bounded
  retry policy instead of terminating the requested user service. Terminal
  unauthorized credentials still stop without retry. The existing setup file
  now carries generation-fenced provider health only, and `radio status`
  exposes `disabled`, `connecting`, `online`, `rate-limited`, `reconciling`,
  `degraded-gap`, `unauthorized`, or `offline` with a bounded error code and no
  provider content or credential. A native Windows credential-backed run
  observed `offline -> online -> stopped/offline` against the existing Slack
  installation.
- `.devcontainer/spacesuit.yaml` is now the sole Radio credential input: its Slack app and
  bot tokens may be literal values, `env://NAME` whole-value references, or
  `op://vault/item/field` 1Password references. `radio enable` resolves those
  values without prompting, validates them, and synchronizes credential
  rotation into the native OS credential store with bounded rollback. Both
  token values and reference strings are removed before canonical
  configuration bytes, configuration digests, resolved plans, logs, and
  evidence are produced. The obsolete interactive password dependency was
  removed.
- `cargo test -p spacesuit-radio --all-features` passed 67 tests.
  `cargo test --workspace --all-targets --all-features` passed 320 tests after
  the credential-resolution correction; only
  the existing explicitly external Docker and k3d cells were ignored. Workspace
  clippy with all targets/features and warnings denied, formatting, diff
  checks, secret scans, and documentation-link checks passed.
- Focused specification tooling schema, trace, coverage, interface, semantic, task,
  readiness, sensitive-change, work-package, and drift checks passed.
- After PR 54, `cargo test --workspace` passed 361 Rust tests with only the
  explicitly external Docker, SSH Git, public Git, and k3d cells ignored;
  workspace Clippy with all targets and warnings denied, formatting, and diff
  checks passed.
- [Quick macOS run 32722893785]([historical workflow run])
  ran the exact merged PR head's bounded Rust checks successfully on hosted
  macOS 15 Apple Silicon in 2m36s and macOS 15 Intel in 4m55s.
- [Quick macOS run 32762421053]([historical workflow run])
  checked out exact pre-merge commit `3d60a4f` and passed the bounded Rust
  checks on hosted macOS 15 Apple Silicon in 2m25s and macOS 15 Intel in
  5m59s. The unsigned packaging precheck was intentionally outside this
  correction run.
- [Quick macOS run 32764787970]([historical workflow run])
  checked out exact pre-merge commit `12144aa` and passed the bounded Rust
  checks on hosted macOS 15 Apple Silicon in 2m53s and macOS 15 Intel in
  5m26s. The unsigned packaging precheck was intentionally outside this
  correction run.
- [Quick macOS run 32768030365]([historical workflow run])
  checked out exact pre-merge commit `682783c` and passed the bounded Rust
  checks on hosted macOS 15 Apple Silicon in 3m07s and macOS 15 Intel in
  5m13s. The unsigned packaging precheck was intentionally outside this
  correction run.
- [Quick macOS run 32865153524]([historical workflow run])
  checked out exact merged commit `effe32f` and passed the bounded Rust checks
  on hosted macOS 15 Apple Silicon in 3m18s and macOS 15 Intel in 6m01s. The
  GitHub timing endpoint reported zero billable macOS milliseconds, so the
  conservative cumulative cloud-mac budget remains USD 2.47 used and USD
  17.53 remaining. The unsigned packaging precheck was intentionally outside
  this correction run.

## Architecture delta

- Added one optional current-user Rust process. It is the only persistent
  runtime process added by WP-020 and is stopped when Radio is disabled.
- Added one private versioned state file plus separately owned encrypted TTL
  spool, replaceable staging, and bounded result areas under the controller's
  user-only root. No database, evidence store, service sidecar, cloud endpoint,
  inbound listener, or second implementation tree was added.
- Added the two frozen provider/app-server interfaces directly in the Radio
  crate and the minimum CLI/provider registrations needed to connect them.
  Slack and Codex protocol objects terminate at their narrow adapters.
- Added only Rust runtime dependencies needed for Slack TLS/WebSocket/HTTP,
  OS credential access, authenticated encryption, strict serialization, and
  the existing Docker/app-server control path. Test and validation tooling is
  not shipped as product runtime behavior.

## Explicitly not proven

G8R remains unaccepted. Hosted macOS compile/test jobs do not prove the required
native Apple Silicon and Intel Docker/Slack lifecycle cells, sleep/wake behavior,
or native Slack notification delivery. The current Slack client was snoozed,
so no native notification claim was inferred from thread delivery.

The pinned app-server tuple does not advertise qualified `requestUserInput`.
The implemented behavior terminates that exact turn visibly as unsupported,
interrupts it without hanging, and never auto-answers. This is the explicitly
allowed disposition in `TC-ACC-RADIO-001` and the frozen driver contract; it is
not a G8R blocker. Spacesuit starts Codex with the owner-required no-approval
policy, so the live model path does not emit an inner-approval request. The
closed signed approval presentation and exact-owner/single-use response path
pass deterministic driver, controller, state, and Slack-adapter tests; no live
approval prompt is claimed.

The native Windows host used for the live Slack cell is the required Windows
10 x64 release-conformance host. Provider rate-limit, retention-gap, history-
permission, initial-outage, reconnect, and stop-responsive retry behavior pass
the required deterministic fault corpus; the provider was not deliberately
hammered to manufacture a live `429`. A fresh replay of all 67 Radio tests on
2026-08-25 passed with zero ignored tests, including bounded `Retry-After`,
closed history gaps, approval correlations, visibly unsupported
`requestUserInput`, restart recovery, attachment resumption, and durable
persist-before-ack behavior. Physical macOS host matrices, native client
notification observation, real host sleep/wake cells, sustained dogfood,
signed release packaging, and the aggregate G8R verdict remain release work
and must not be inferred from this report.

The aggregate trusted specification tooling wrapper continues to reject the unchanged local
tool installation because its physical CRLF bytes do not match the pinned
enforcement-root byte digest. No specification tooling implementation file was modified;
the focused validators listed above passed.
