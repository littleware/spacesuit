# WP-019 direct Radio feasibility result

Result: passed

Merged as `7d6f4fb` through
[PR 24](https://github.com/spacesuitdev/spacesuit/pull/24).
The accepted testcase's missing pointer to the existing focused Rust driver
test was corrected without runtime changes in `3b11c65` through
[PR 27](https://github.com/spacesuitdev/spacesuit/pull/27).

WP-019 proved the bounded direct-control architecture on native Windows x64
(Windows 10 Pro 22H2 build `19045.6456`) with Docker Desktop's Linux engine. It
did not build or test a Slack provider; this is feasibility evidence, not the
separate Windows 11 release-conformance cell.

## Proven

- The tested official tuple was Codex `rust-v0.149.0`, source commit
  `758ef40f50c1a458425c7cfbf1eb12cbc07af0b0`, native Windows executable digest
  `sha256:14b7e6b2356e82d1d9275579eaa588757b4e0a501b65dcc19fccdf77bd83dc00`,
  and Linux app-server digest
  `sha256:bbc3341e44c9ead340ed9570c17be936e37870f570751a941699ffd04d672827`.
- A bounded native Rust direct probe completed initialize, thread start/resume,
  turn start, correlated progress, and final result through backend
  exec/attach stdio.
- The official native Windows CLI steered an active turn to the exact final
  marker `CLI-STEER-PROVED` and interrupted a second active turn, which reached
  the visible `Conversation interrupted` terminal state.
- The native CLI, direct Radio path, and Codex Desktop sequentially resumed one
  persisted thread on one already-running app-server. Desktop reconnect and
  no-prompt full-control operation also passed.
- Container-engine inspection found the app-server and tools only in the
  primary environment, no second server, no published port, and no listener in
  Radio-only mode.
- Focused tests proved conditional bidirectional workspace-path normalization,
  opaque compatible/non-path content, unchanged prompt text, and fail-closed
  unknown required path surfaces.
- Local format, clippy-with-warnings-denied, and full workspace tests passed.
  [Quick macOS run 32682990902]([historical workflow run])
  passed the same bounded Rust checks on ARM64 and Intel.
- Both disposable environments, containers, volumes, state records, test
  configuration, and exported schemas were removed; final inventory was zero.

## Deliberately deferred

- Slack connectivity, delivery/recovery behavior, attachments, approvals,
  `requestUserInput`, notifications, and the provider fault corpus belong to
  WP-020/G8R.
- Complete qualification of every future upstream path-bearing response is not
  claimed. A `skills/list` Windows decode warning was observed when bundled
  skills were enabled; it did not affect the bounded control operations and is
  a later source/schema compatibility qualification item. No general protocol
  proxy or speculative compatibility framework was added.
