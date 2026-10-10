# Personal instructions — issue 185

Windows/Docker Desktop, codex-cli 0.153.2; synthetic inputs. Format, Clippy, and full Rust tests passed.
Using the `d002ff6` harness against the reduced implementation, `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_propagates_personal_codex_instructions -- --ignored --exact --nocapture`
passed actual session-context layering, override fallback, refresh/removal, opt-out,
private transfer, and conflict preservation. The disposable harness was removed;
owned resources were cleaned. No model-response/macOS claim. Final specification tooling receipt: PR.
