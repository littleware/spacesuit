# WP-001 feasibility result — 2026-08-21

## Verdict

**G1 verdict: accepted.** The frozen feasibility cell proved that the official
CLI, Codex Desktop, and a minimal direct app-server client can control Codex in
the container and can sequentially continue the same thread on one running
app-server. Slack was explicitly deferred to WP-020/G8R and was not used to
reach this verdict.

## Frozen cell

- Upstream source: `openai/codex` tag `rust-v0.149.0`, commit
  `758ef40f50c1a458425c7cfbf1eb12cbc07af0b0`.
- Native Windows CLI: `codex-cli 0.149.0`, SHA-256
  `14B7E6B2356E82D1D9275579EAA588757B4E0A501B65DCC19FCCDF77BD83DC00`.
- Native Linux CLI/app-server: `codex-cli 0.149.0`, SHA-256
  `BBC3341E44C9EAD340ED9570C17BE936E37870F570751A941699FFD04D672827`.
- Linux code-mode host SHA-256:
  `BA0F620A1D242A7555750E96C30C4C03B8B89EC0D4CFF987E21BCD79FA18A363`.
- Codex Desktop build: `26.818.4152.0`.
- Container base: `debian:bookworm-slim`, digest
  `sha256:7b140f374b289a7c2befc338f42ebe6441b7ea838a042bbd5acbfca6ec875818`.
- Docker client/server: `29.3.1`; native Windows 11 x64 host.

## Results

1. **CLI Remote passed.** The unmodified native Windows CLI reached the Linux
   app-server through authenticated host loopback, performed real
   container-side work, and reconnected/resumed. The narrow disposable shim
   normalized only source/schema-qualified cross-OS path metadata.
2. **Desktop SSH passed.** Desktop's built-in SSH and official app-server proxy
   performed container-side work, reconnected, and completed a second
   operation. A final Full Control run completed without an approval prompt.
3. **Direct Radio control passed.** A disposable native Rust client used
   backend exec/attach stdio to initialize, start/resume the thread, and receive
   correlated progress/final results from the official app-server.
4. **Same server and thread passed.** CLI, the direct client, and Desktop
   sequentially continued the exact thread on the already-running app-server;
   the owner observed the dependent `CLI-HANDOFF-DONE` and
   `RADIO-HANDOFF-DONE` markers. No transcript import or second app-server was
   used.
5. **Steer and interrupt passed.** The official Remote CLI steered an active
   turn to replace `ORIGINAL` with `STEERED` and returned `STEER-DONE`. A second
   active turn immediately reported `Conversation interrupted`; its result
   file remained absent. A detached background terminal is intentionally
   separate from turn interruption and was stopped with the CLI's `/stop`
   operation.

Independent container inspection verified the file effects and process
placement. Selected tool execution remained in the container; no host-side
Codex fallback was used.

## Scope and cleanup

This is a feasibility result, not production qualification. It does not prove
simultaneous multi-client control, the production compatibility matrix,
security/reliability/performance, or Slack provider behavior. Slack feasibility
is deferred to WP-020/G8R.

No Spacesuit product code or reusable test/evidence system was retained. The
temporary shim, probe, binaries, credentials, processes, endpoints, source
checkout, and container resources were disposable; this concise secret-free
report is the only retained WP-001 result.
