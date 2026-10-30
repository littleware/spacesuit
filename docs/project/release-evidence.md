# Release qualification

Spacesuit treats a capability as qualified only when its user-visible behavior
has been exercised on the claimed host and runtime. A build, open port,
successful handshake, or passing schema check is not by itself a product
qualification.

Automated checks remain ordinary source-controlled tests. Manual platform runs
are reported as concise outcomes without credentials, user content, raw
transcripts, caches, or copied binaries.

## Current qualification

The development, Radio Hub and Runtime Controller images use Chainguard Wolfi
runtime bases. Debian appears only in discarded Rust build stages. The
[release checkpoint](../../spec/reports/work-packages/WP-017/status-checkpoint-2026-09-24.md)
records the current results and the remaining owner-deferred work.

Native Windows 10 x64 with Docker Desktop Linux containers has passed project
launch, authenticated Codex operation, same-task CLI/Desktop/Slack handoff,
workspace and permission recovery, and the integrated Mission Control
lifecycle journeys. The current [Mission Control evidence](../../spec/reports/work-packages/WP-021/result.md)
records Fresh creation/retry/cancellation, Settings, formatted replies and
attachments, Hub recovery, active Stop/Delete and native registration cleanup.
These dated results retain their tested source and artifact identities.

Saved Codex Desktop connections and projects can remain after container
removal. The owner accepted this as a known issue for the current release,
with the [manual cleanup workaround](../operations/cleanup.md#codex-desktop-connections).
Automatic registration remains enabled. Automatic saved-entry cleanup is
deferred until a suitable programmatic operation is available, not claimed
as passing qualification.

Physical Apple Silicon with OrbStack has also completed the owner-selected
Mac retests, including network admission, mutable Codex configuration, failed
launch cleanup/retry, Hub recovery, managed resume, active-work reconnect,
permissions and the unsigned package. The checkpoint links the exact issue-113
results. On October 30, the owner confirmed all physical Mac/runtime
coverage is complete. The owner also marked the two recorded stale-handle
cleanup and direct-OrbStack cancellation findings done. This is owner-provided
closeout, not a new automated test result.

The [fixed-artifact report](../../spec/reports/work-packages/WP-017/fixed-artifacts-2026-09-25.md)
identifies the local Windows 0.1.0 package built from merged `935a78753ba3`
and the three audited local AMD64 images. Windows fresh/repeated installation,
rollback, upgrade and uninstall pass. The normal installed command uses that
build; an existing active Desktop task survived client reconnection without
restarting its container or Codex server. The three fixed images pass the
existing executable and authenticated SSH checks. Hosted Apple Silicon and
Intel pass Rust and unsigned package checks at the same native source.

Hosted Mac package checks are ephemeral unsigned prechecks. They do not
supply retained final Mac packages, Developer ID trust, notarization or
physical runtime evidence. Signing, public download/registry verification,
remaining mobile cells and final vulnerability checks remain open
under the owner's recorded deferrals.

## Candidate automation

Select `windows_only` in **Candidate build and prequalification** to run the
Windows Rust checks and unsigned packaging without image builds, scans, Codex
image-release lookup or registry access. This selection cannot be combined
with `publish_image`. The package check installs the actual extracted ZIP
twice, checks the installed command's version and source revision, then
uninstalls it and verifies restoration of user and machine PATH. The disposable
hosted runner does not replace native Windows 10 qualification or signing.

The candidate workflow resolves one source revision and one official Codex
release for image-including runs, then builds the base, Radio Hub and Runtime
Controller for Linux AMD64 and ARM64 on native architecture runners. Each architecture uses its
own candidate tag; publication combines their immutable inputs into the
multi-architecture candidate. Published candidates use a unique
source/run/attempt tag.
Version-tag triggers also create candidates; this workflow cannot move
`latest`, major, minor, or final version aliases.

Use **Re-run all jobs** when retrying a candidate, so both architecture builds
belong to the new attempt. Assembly fails if either input is unavailable.

When candidate publication is enabled, each of the six immutable platform
images is scanned for OS/library vulnerabilities and secrets. Unfixed
high/critical findings fail the checks. Build-only runs load and scan all three
images on each native runner and exercise fresh SSH keys and host-key scanning
without registry publication. They produce runtime prechecks; published artifact
digests, provenance and SBOM attestations still require separate verification.
Windows archive creation runs independently of image publication and scans;
its success does not make a failed image run pass. The archives remain
explicitly unsigned prechecks.

Final publication verifies the exact signed artifacts, Mac notarization,
dependency inventories, notices, image scans, transfer integrity, installation
and ownership-safe removal. There is no sustained-use quota or separate
aggregate owner release acceptance. G9 records automated pipeline checks;
missing artifact checks still fail visibly.

## Release rule

A release claim must identify the host, architecture, runtime, selected image,
native client, and external service involved. Required negative behavior must
be tested from the origin it is intended to constrain. Security-sensitive
checks must also verify that credentials and controller-owned policy remain
outside the managed environment.

Packaging qualification verifies the exact package contents, checksums,
installation, PATH behavior, upgrade or reinstall behavior, ownership-safe
uninstall, and execution of the installed binaries. Signing, provenance,
software bills of materials, and vulnerability results are release-pipeline
outputs; their existence must be checked on the actual published artifact and
must never be inferred from a local build.

Any required journey that fails or cannot be run remains visibly unqualified.
It is not replaced by a mock, a weaker intermediate check, or an undocumented
fallback.

See the [platform matrix](../reference/platform-matrix.md),
[security model](../security/model.md), and
[contributing guide](contributing.md).
