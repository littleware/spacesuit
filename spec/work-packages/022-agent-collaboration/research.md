# WP-022: Issue #91 analysis and minimal integration

Review date: 2026-10-01. This is design/source evidence, not a runtime result.
Canonical checkout: main `0b9e5ad22d036f2b92d5a85b70e021c6bda5c279` with the
authored amendments in this change. Owner direction permits container payloads
and prohibits new host executables. Gate and decision status remains in plan.md.

## Why this design fits Spacesuit

The product gives the owner reproducible coding environments and access to the
same stock-Codex work. Collaboration should add explicit useful peer input to
that work, not become its scheduler or source of truth. Existing Hub authority,
environment sessions and provider adapters already supply the necessary trust
and transport boundaries. A second service or database would duplicate them.

The worker exists because issue #91 requires exclusive collaboration code to
be absent from default executables/images. An always-linked feature flag cannot
meet that constraint. The much smaller command gives agents the request/receipt
interaction without copying the policy engine into every environment. Both are
Linux container programs; Windows/macOS installs only retain the packaged bytes.

The Controller owns deployment/removal because it already owns runtime lifecycle.
The Hub owns the child because it already owns authentication, state and delivery.
Moving policy into the Controller would require another transport and distributed
state coordination. The agent command must run where Codex can attribute its
execution. This decomposition adds no host service or new deployment unit and
does not pre-design a Kubernetes implementation.

## Refreshed source findings

| Existing source at the reviewed main | Consequence |
| --- | --- |
| `crates/spacesuit-radio/src/hub.rs`, `hub_state.rs`, `spool.rs` | Extend the bounded existing Hub state/spool; retain one writer and separate publication/recipient outcomes. The 16 KiB ordinary admin body is unsuitable for executable bytes; Hub state also has an existing 4 MiB bound. Capacity changes need measured approval. |
| `crates/spacesuit-provider-docker/src/radio_system.rs`, `images/system/spacesuit-system.compose.yaml` | Use verified backend/Controller materialization into owned existing storage; the hardened Hub has no engine socket and cannot gain one. `/run` and `/tmp` are noexec; state-volume execution still needs D1 qualification. |
| `crates/spacesuit-radio/src/environment_session.rs`, `crates/spacesuit-agent-session/src/files.rs` | Current session v3 supports exact verified restaging using digest, length, ownership/stable identity and atomic publication. Issue #91's earlier create-only premise is stale. Reuse current receipt transfer, retaining logical admission/publication state. Attachment transfer does not authorize executable installation. |
| `crates/spacesuit-radio/src/driver_contract.rs`, `crates/spacesuit-radio/src/driver.rs` | Driver v5 has no normalized completed-command event or advisory-input command. Do not reinterpret ordinary `resume-turn` or arbitrary output as collaboration. Version and test the explicit adapter additions in T001/D6. |
| `crates/spacesuit-core/src/process/supervised.rs` | Existing supervision captures finite commands; persistent bounded pipe requests need a small explicit integration, not an assumed ready-made RPC host. |
| `crates/spacesuit-cli/src/bin/spacesuit-setup.rs`, `packaging/`, release workflow, default Dockerfiles | Extend existing installer ownership and target packaging. Separately build/exclude exclusive policy code; inspect actual shipped artifacts and dependency graphs. No target size or runtime budget has been measured here. |

[PR #166](https://github.com/littleware/spacesuit/pull/166) was open during review.
Its lifecycle implementation was inspected at
`0ed0d74fa62fcb1edca94cc9db9e0e9cc63dc9d4`; a later observed head was
`b0f62a92c7473f86073b06aba2fcfeba0f4959e6`, which is not claimed reviewed here.
The inspected change moves default-allow lifecycle into the Runtime Controller,
adds prepared-project registration/private configuration transfer, and shares
ownership across CLI/Slack. Reuse that owner after refreshing the merged change.
It does not implement collaboration, update running environments merely by
registering a project, supply executable deployment or close WP-022/G10 gates.
Do not duplicate its lifecycle in a new CLI watcher or put engine authority
inside the Hub.

## Prior D5 evidence and limits

[Draft PR #92's plan at its reviewed revision]([historical revision]#d5-final-mechanism-qualification-2026-09-16)
records the 2026-09-16 mechanism qualification. It used stock Codex 0.153.2 on
Linux x86_64, actual unchanged Radio SSH/environment-session code, a disposable
admission adapter, 47 deterministic model requests and a separate two-turn
live-model exchange. This change did not rerun those probes.

The recorded path authenticated successful completed native command execution,
staged a separately consumed admission receipt, rejected forged supplied source
IDs, preserved active/idle advisory delivery and pending approval, allowed a
second client, and retained an attempted record after transport acknowledgement
loss. The command representation was Linux Bash with literal encoded JSON,
not a portable argv contract. Skill exposure was established by a subsequent
normal turn; revocation required backend fencing despite historical instructions.

Provider publication used a fixture, not live Slack. A temporary journal was
test state, not a selected production store. Installed payload lifecycle, actual
Hub crash/writer races, group ordering, simultaneous approval races and all
supported shell/host/architecture cells remain unproven. The recorded source
and schema digests, commands and earlier screens remain in that fixed evidence
reference; no newer Codex release is qualified by it.

Creation-time dynamic tools did not support retrofitting an existing conversation.
The tested upstream queue could replay after start and before removal. Neither
is the selected mechanism. A command waiting for admission before its completion
would depend on unqualified live-output attribution; hence the separate receipt
invocation. Exact-ID input settlement remains necessary: text matching cannot
turn delivery-unknown into confirmed delivery.

## Review conclusion

The minimum implementation is fixed payload packaging plus bounded extensions to
existing owners: one optional Hub child, one small agent command, selected skills,
explicit configuration/lifecycle contracts and normalized driver operations.
That source review alone did not qualify a complete loader or release-ready
collaboration. The owner subsequently directed implementation on 2026-10-01,
overriding the former T001/G10 sequencing. The current implementation contract
and `spec/reports/work-packages/WP-022/result.md` record the schemas, measured
materialization/resource evidence and remaining acceptance limits.
TC-ACC-RADIO-004, TC-CON-RADIO-004 and TC-SEC-RADIO-005 map all 18 issue acceptance
cases to product evidence; the historical probes above do not close those cases.
