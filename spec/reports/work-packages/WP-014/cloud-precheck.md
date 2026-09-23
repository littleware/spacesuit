# WP-014 hosted macOS precheck

## 2026-09-23 Issue 113 DMG creation diagnostic

The physical replay at `baa6242248535768eec9fb6e90a3d3fe6185c06e` passed
unsigned package smoke, but its first separate package build exited before
creating a DMG without a diagnostic. Its later successful build does not
establish the cause of that initial failure. The existing creation command now
exposes native output on stderr and names a failing exit status and retained
staging directory. JSON-only stdout and the package trust policy are unchanged;
there is no new retry or claim that the original cause has been repaired.

`bash -n packaging/macos/package.sh` passed. An in-memory probe executed the
actual script's failure function and creation statement with success and an
injected exit 47: diagnostics reached stderr, stdout stayed empty, and the
failure returned the existing typed exit 2 with the original exit 47 named.
This proves the bounded diagnostic branch, not native DMG creation. Exact
committed-source validation and the existing Apple Silicon/Intel unsigned
package-precheck results are recorded with the pull request. The hosted run
also includes the merged managed-resume correction; it cannot qualify physical
OrbStack resume, signing, or the owner-excluded Desktop startup observation.

## 2026-09-22 Issue 113 mounted-DMG cleanup correction

The physical retest reported successful package assertions followed by a busy
DMG detach. The EXIT trap ignored that failure and tried to remove its still
mounted, read-only contents. The existing package smoke now retries normal
detach at most three times with one-second intervals. It removes scratch only
after detach succeeds; otherwise it reports and retains the owned mount and
directory. Cleanup preserves an earlier failure status and fails an otherwise
successful run if cleanup cannot finish. It never forces detach.

This is a bounded correction to the existing WP-014 T003 package test; no
product behavior, package trust policy, interface, dependency or new test
harness changes. `bash -n tests/platform/macos/package-smoke.sh` passes.
The exact committed trusted validation and existing hosted Apple Silicon/Intel
package-precheck results are recorded with the pull request. The hosted run
also tests the merged Issue 113 reconnect corrections, but does not claim a
physical OrbStack runtime replay or release-signing qualification.

[Run 35828706646]([historical workflow run])
tested the implementation at `ed5477bade580f1c4794527209fa93e6de1bcc0e`.
Apple Silicon passed all Rust and package checks in 8m33s. Intel passed Rust
checks, then the job's 15-minute deadline cancelled its release build; it did
not complete package qualification. The existing workflow now permits 30 minutes
only when the optional package precheck is selected; ordinary Rust-only runs
remain limited to 15 minutes. The complete replay is recorded with the PR.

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
