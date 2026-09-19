# System security control registry

| Control | Intent | Primary negative evidence |
| --- | --- | --- |
| [CTRL-SEC-001](CTRL-SEC-001.md) | Make the hierarchical configuration the sole grant authority. | `TC-SEC-PLATFORM-001` |
| [CTRL-SEC-002](CTRL-SEC-002.md) | Gate and isolate credentials through opaque one-way materialization. | `TC-SEC-PLATFORM-002` |
| [CTRL-SEC-003](CTRL-SEC-003.md) | Enforce and actively verify exact network authority from every governed origin. | `TC-SEC-PLATFORM-003` |
| [CTRL-SEC-004](CTRL-SEC-004.md) | Quiesce all governed work when enforcement health is lost. | `TC-SEC-PLATFORM-004` |
| [CTRL-SEC-005](CTRL-SEC-005.md) | Restrict mutation and cleanup to proven-owned resources and authorized scopes. | `TC-SEC-PLATFORM-005` |
| [CTRL-SEC-006](CTRL-SEC-006.md) | Preserve typed projection and path boundaries without mechanism substitution. | `TC-SEC-PLATFORM-006` |
| [CTRL-SEC-007](CTRL-SEC-007.md) | Keep observability bounded, metadata-only, redacted, and consent-aware. | `TC-SEC-PLATFORM-007` |
| [CTRL-SEC-008](CTRL-SEC-008.md) | Prevent backend defaults or limitations from broadening authority. | `TC-SEC-PLATFORM-008` |
| [CTRL-SEC-009](CTRL-SEC-009.md) | Verify artifact integrity, provenance, licensing, and activation. | `TC-SEC-PLATFORM-009` |
| [CTRL-SEC-010](CTRL-SEC-010.md) | Authenticate the exact Radio principal, fence one writer, and deny all remote outer-authority changes. | `TC-SEC-RADIO-001` |
| [CTRL-SEC-011](CTRL-SEC-011.md) | Keep Radio outbound-only, Slack credentials host-only, and the native Rust client bound to the pinned app-server contract. | `TC-SEC-RADIO-002` |
| [CTRL-SEC-012](CTRL-SEC-012.md) | Make Radio delivery and attachments bounded, idempotent, locally authoritative, and recoverable without an exactly-once claim. | `TC-SEC-RADIO-003` |

Controls describe required design and evidence. Their draft status does not
claim implementation. Each control becomes enforceable only for the exact
platform/backend cells whose negative evidence passes.
