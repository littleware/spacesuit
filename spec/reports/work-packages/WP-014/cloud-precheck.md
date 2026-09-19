# WP-014 hosted macOS precheck

Disposition: implementation and bounded hosted package prechecks passed; G2 is
not accepted because its real-runtime, release-trust, and sustained-use cells
remain outstanding.

GitHub Actions run
[32757599891]([historical workflow run])
tested signed source revision `7eeaae16dcc36519ef56f1480e250acc5186753b`.

## Passed evidence

- macOS 15 Apple Silicon, Darwin 24.6.0, native
  `aarch64-apple-darwin`, Rust 1.94.1: formatting, warnings-denied Clippy, all
  ordinary workspace tests, and the unsigned package precheck passed in five
  minutes.
- macOS 15 Intel, Darwin 24.6.0, native `x86_64-apple-darwin`, Rust 1.94.1:
  the same checks passed in ten minutes and sixteen seconds.
- Each package precheck built the correct native Rust executables and an
  unmistakably unsigned DMG from a clean exact source revision; verified its
  digest, image, native architecture, release manifest, Bash completion, and
  Zsh completion; and rejected packaging without release trust.
- The package-bound setup rejected a substituted payload before installing an
  executable or ownership manifest. Install, repeat update, modified-owned-file
  refusal, foreign-file preservation, and owned-only uninstall all passed.
- Rust fault tests passed for interrupted update rollback/retry, interrupted
  uninstall completion, modified-owned-file refusal, unsafe link refusal on
  macOS, and preservation of unrelated files.

The two hosted jobs consumed only the bounded native cells above and stayed
within the owner's aggregate cloud-Mac budget.

## G2 boundary

This evidence does not satisfy G2. GitHub-hosted macOS runners do not provide
the required nested Docker Desktop and OrbStack daily-driver cells, and no
Apple Developer ID/notarization credentials were supplied. The following
remain for release qualification on suitable real hosts:

- Apple Silicon and Intel through both Docker Desktop and OrbStack;
- Developer ID signing, Apple notarization, stapling, and Gatekeeper positive
  and negative evidence for the exact release artifacts;
- real environment lifecycle, Codex interactive/headless use, detach,
  reconnect, restart, Finder-selected runtime-shared paths, performance, and
  sustained dogfood.

No unsigned artifact is represented as releasable, no hosted precheck is
represented as a runtime cell, and no G2 verdict is inferred.

## 2026-08-29 current-branch refresh

[Run 33239725133]([historical workflow run])
tested exact revision `e80e174e8155e636dfab978edc3a8ea3ed51c94e`.
Both macOS 15 cells passed formatting, warnings-denied workspace Clippy, the
complete all-feature workspace test suite, and the unsigned package precheck.
The first attempt exposed a macOS-only visibility error in SSH permission
error handling; the narrow correction was committed and this unchanged replay
passed on both Apple Silicon and Intel. GitHub reported zero billable macOS
milliseconds for the two corrected jobs.
