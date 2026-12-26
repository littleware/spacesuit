# WP-017 candidate pipeline and security prequalification, 2026-09-18

Status: partial, release blocked. No G9 verdict or final publication is claimed.

## Candidate workflow correction

[Product PR 98](https://github.com/spacesuitdev/spacesuit/pull/98) changed only
`.github/workflows/release-candidate.yml` and the release-evidence guide. It
was squash-merged as `e580bf1725432269f079ec3d80317b373f85f291` after validation.
Validated workflow revision: `70d4b69c1a160400f74f07f440f3e4ec16671e87`, on
product base `1b609c4f2cbccb75aeeb7212dd4b46352f0422da`. The real candidate run
built the separate image correction source
`87c0aa45082694e330a4d0d3a9e1c2cd0bd07de1` from product PR 99.

- Every trigger uses a unique source/run/attempt candidate tag. The workflow
  cannot assign final version, major/minor, or latest aliases.
- One official Codex release is resolved for both architectures. Validation
  continues to fetch latest private spec main; no specification revision pin
  was added.
- All three image indexes and six platform digests are checked. Missing,
  duplicate, or malformed platform identities fail.
- Base, Radio Hub, and Runtime Controller each receive AMD64 and ARM64
  vulnerability/secret scans. Unfixed high/critical findings fail; remaining
  scans continue after an earlier scan fails when all inputs are valid.
- Windows uses the repository Rust toolchain, and each native formatting,
  Clippy, and test failure stops its PowerShell step immediately.
- Both architectures build on native hosted runners. Candidate indexes are
  assembled from immutable inputs from the same run and attempt. Reruns must
  use **Re-run all jobs**; missing inputs fail rather than borrowing an earlier
  attempt. This adds no product process, dependency, or evidence store.

The complete trusted pre-implementation bootstrap passed on the product base
above, using freshly fetched private main
`315ee0bebbaea86b333d5cb0b1f75bb786d78559`. Enforcement root:
`sha256:675d323ddc92a8cb305ef68ec244772f6ee91599e211ab41a76908e37ebb168b`;
exit zero, elapsed 298,899 ms. Focused canonical WP-017 schema, trace,
semantics, tasks, readiness, and delta checks passed before that run.

Actionlint 1.7.12 passed. The actual embedded workflow Bash scripts passed
branch/tag candidate creation, distinct rerun tagging, complete six-platform
resolution, missing/duplicate/malformed manifest rejection, latest/explicit
Codex release selection, and malformed/mismatched release rejection.
Real PowerShell native-exit probes proved formatting, Clippy, and test failures
stop the actual workflow step before later commands. Probe containers were
disposable, network-disabled, and removed. No custom test runner was retained.

Post-change native Windows formatting, strict Clippy, and the locked workspace
suite passed: 972 tests passed, zero failed, 16 ignored. The hosted Windows
job also passed. An initial post-change trusted bootstrap rejected the draft
WP-017 lifecycle metadata after 300,101 ms. The diagnostic run passed all 336
tooling tests and preceding checks; it identified that lifecycle rejection.
After the existing approved prequalification scope entered review, validation
of the initial workflow revision passed in 297,489 ms. Validation of the final
native-runner revision above passed in 388,313 ms, using latest private main
`99515ebf1f33ed6602526a04566685f81f97e670` and the same enforcement root.

The actual native assembly fragment also passed three-image immutable
assembly and missing/malformed-input rejection probes. The tag fragment
produced 12 distinct identities across three images, two architectures, and
two attempts. These were disposable boundary probes, not a retained runner.
The superseded emulated
[build-only run 35391670382]([historical workflow run])
was cancelled after its Windows checks passed; it did not publish or scan
images and is not counted as a successful image build run.

## Real native candidate run

[Run 35398882052]([historical workflow run])
used the workflow and product revisions above, official Codex
`rust-v0.155.0`, and candidate tag
`candidate-87c0aa450826-35398882052-1`. Source validation, hosted Windows,
all six native image builds, immutable index assembly, and exact platform
resolution passed. All six Trivy 0.70.0 scans executed, including those after
the first failed scan. They failed on actual vulnerability findings with no
scanner execution errors. The unsigned package job was correctly skipped.
No final release alias was assigned.

| Image | AMD64 high / critical | ARM64 high / critical | Distinct CVEs per architecture |
| --- | ---: | ---: | ---: |
| Base | 79 / 8 | 79 / 8 | 32 |
| Radio Hub | 45 / 1 | 45 / 1 | 11 |
| Runtime Controller | 43 / 0 | 43 / 0 | 8 |

The base, Hub, and Controller index digests respectively are:

- `sha256:ee781e9cc885a7bc5741a016a4a07e8b3b44103a633c1192985a74d6907a2ec7`
- `sha256:6493bcc5c0af9cbe241a4691c2357adca1745d9a8fe41bb3f359d02e043918f5`
- `sha256:28a8951c539ffef3b6b2c52c4d30e7eb5333db47657c8606df5974593159154c`

The actual scanned platform identities were:

| Image/platform | SHA-256 digest |
| --- | --- |
| Base AMD64 | `d694253761a5697a21ff87898fd3472ff308ea864897117690da43a6576f17ef` |
| Base ARM64 | `699c20f0a6c805c4c16ec8cba9c91026d3a63d3b24452901689abc6da279834f` |
| Radio Hub AMD64 | `1b9d9ba915eb730dcee93e824a3fd497e02d00769c8071e86c30261d4a9b40de` |
| Radio Hub ARM64 | `a8d7017946ff293ce2529b989835acde8eecb6e196c34be2dbffd1430c0abc07` |
| Runtime Controller AMD64 | `17a0e76d16d84e209dac25df39ecab77cba71d5332d636f9044ac8586fc1c472` |
| Runtime Controller ARM64 | `da9956c641d36c08c36a12a35a7dd5405f3914657afb1fcba3d236721d168c49` |

This closes the bounded T007 execution and coverage correction. It does not
complete TC-SEC-PLATFORM-009 or accept G9: all three images still fail the
release vulnerability criterion, and the remaining inventory and distribution
checks are open.

## Fresh merged-main Windows build

After product PRs 98 and 99 merged, a clean detached worktree at
`ba44001c62c20d13a38b2686a0302ad80487b4f3` consumed latest private main
`4c15ae4993edcc177dbceccdff68ae98d11617b9`. Refresh preserved local amendments
by comparing existing bytes with their prior private input; 700 files were
checked and only two report files changed.

Native Windows formatting, strict locked all-target/all-feature Clippy, and
the locked all-feature workspace suite passed again: 972 tests passed,
zero failed, 16 ignored. `packaging/windows/package.ps1 -OutputDirectory
<new-task-owned-directory>` built the release CLI and setup executables in
2 minutes 49 seconds. The ZIP's exact five-file layout, manifest identity,
and every declared payload digest passed verification.

- ZIP SHA-256:
  `540920d7dc7d563bf043968e10d06d08ee6b9fb5e9b80fe2af7f252b9ec15bb4`.
- CLI SHA-256:
  `0441e8eb992e693c63843cbeb9fb2fa34dff421fe8ed36c8c35fb7dceb8c3e71`.
- Setup SHA-256:
  `13bc2d1e29e70206ba8080cd1c4d134684b906c8caf8589360a5ee922251b4dc`.
- Both executables report `NotSigned`. This is an unsigned development
  precheck, not qualification of a distributable signed release.

Automatic approval review rejected the proposed combined temporary installer,
PATH-preservation, rollback, uninstall, and cleanup command before execution,
with only `blocked by policy` as its reason. No installer result is claimed.
A narrower development CLI refresh succeeded: verified staging, one reversible
file replacement, and retention of the previous executable. `Get-Command
spacesuit`, the selected file's hash, and new native PowerShell and `cmd.exe`
processes all confirmed the merged-main revision above. This did not change
PATH or invoke the package installer. Interactive Windows Terminal and clean
ordinary-account signed installation still require their own evidence.

The installation Hub and Runtime Controller remained healthy, with unchanged
project/environment/thread/attachment counts immediately after the refresh.
Existing running user environments and services were not replaced. The source
and image worktrees are byte-identical under `crates/`, `images/`, `schemas/`,
`Cargo.toml`, and `Cargo.lock`; these prechecks still do not form one final
frozen, signed release artifact set.

## Bounded live Slack Web observation

The existing installed Hub was healthy and reported one project, two
environments, two threads, three attachments, and an empty outbox. App Home's
Needs you and All work navigation both returned all three visible tasks;
all were explicitly unavailable. New task opened with Fresh selected, no
prompt field, and the current-configuration source default. Fresh was
unavailable for the existing host registration. Cancel returned to App Home,
and the Hub counts remained unchanged. No task, message, attachment, or model
turn was submitted. This proves only these Web navigation observations;
provisioning, live conversation, multi-project, active-work handover, and
native mobile acceptance remain unproven. The existing user draft was retained.
Projects and project details also opened successfully. Details reported zero
active Radio sessions, zero of two environments available, and an available
Runtime Controller. Read-only host process inspection found no running native
Fresh worker. This explains the missing worker availability; it does not prove
the cause of either environment's unavailable session or qualify recovery.

## Live Fresh creation follow-up: failed

An ordinary-user native `spacesuit radio fresh enable` worker using the
merged-main CLI restored the registered local host/template to the Slack Web
New task choices. One Fresh task selected the existing Spacesuit project,
the registered standard template, and branch `main`. No initial prompt,
ordinary message, attachment, or model turn was submitted. The existing user
draft was preserved.

The new task reached Starting, then reported an uncertain creation outcome.
The native journal proved source resolution, workspace/container creation,
container startup, and Codex image inspection succeeded. Its retained runtime
record contains Codex `0.153.2` and the Fresh claim, but no completed Fresh
registration. The owned container contains no running app-server or SSH
service. Native environment status reports Ready at the container layer;
that does not establish a usable task or pass this acceptance cell.

One owner Retry setup action reconciled the same creation. The second source
resolution attempt ended with a failed terminal journal record; the same
container identity and start time remained, without a duplicate environment.
The task remained uncertain. Recovery inspection reported
`provider-outcome-partial`, manual inspection, and no applicable recovery
action. Bounded native logs and worker stdout/stderr contained no error
record explaining the first failure. Source inspection confirms the worker
discards the attempt's specific error when publishing an uncertain outcome.
The original cause is unproven; it is not attributed to the closed lock issue.

This exercised the current CLI with the installation's existing Hub,
Controller, and older registered base image. It did not exercise one frozen
set of the newly built candidate artifacts. Healthy installation services and
ready project setup were observed, but neither establishes successful Fresh
activation. Creation recovery, ready-only first message, approvals,
attachments, concurrent projects, and active-work handover remain open.

The task-owned worker was stopped after verifying its exact PID, creation
time, and executable against the creation receipt. Its failed environment,
18 journal records, native claim, and original host registration were retained
for diagnosis. No cancellation, forced recovery, or deletion was attempted;
existing user environments and processes were not stopped or replaced.

## Initial security findings

Trivy 0.70.0 was downloaded from its official release and its published
SHA-256 verified. The scan used the same scanner version selected by the
existing pinned Actions scanner. Database update: 2026-09-18.

```text
trivy image --image-src docker --scanners vuln,secret --severity HIGH,CRITICAL --ignore-unfixed=false --exit-code 1 --format json --output <disposable-output> --cache-dir <disposable-cache> --timeout 10m spacesuit-base:wp004-0b490ba-amd64
```

The freshly built AMD64 image failed with 92 package findings: 84 high and
eight critical, representing 37 distinct CVEs. Three generated SSH host
private keys were also found under `/etc/ssh/`. No private-key content is
retained here. Scanner results are unresolved findings, not an assertion
that every reported issue is exploitable in every product path.

A disposable root container ran `apt-get update -qq`, `apt-cache policy
libpcre2-8-0 libsqlite3-0 gh openssh-client`, and `apt-get --simulate upgrade`.
It confirmed six available package upgrades, including the reported fixed
versions `libpcre2-8-0 10.46-1~deb13u2` and
`libsqlite3-0 3.46.1-7+deb13u2`. The configured Debian 13 channel had no newer
GitHub CLI or OpenSSH package than the installed versions.

Debian also currently records unresolved entries for
[GitHub CLI CVE-2026-48501](https://security-tracker.debian.org/tracker/CVE-2026-48501),
[OpenSSH CVE-2026-60002](https://security-tracker.debian.org/tracker/CVE-2026-60002),
[LMDB CVE-2019-16224](https://security-tracker.debian.org/tracker/CVE-2019-16224),
and [libxml2 CVE-2026-6653](https://security-tracker.debian.org/tracker/CVE-2026-6653).
These need individual remediation or evidence-based disposition. No finding
was waived, ignored, or counted as passing because no stable-channel fix exists.

The scan found zero language-package inventory files. This image scan alone
does not establish a complete Rust/upstream-native dependency inventory or
license verdict. Those required release checks remain open.

A separate Trivy filesystem vulnerability scan of the product's Cargo.lock,
with library scanning, high/critical severities, unfixed findings included,
and offline dependency identification, passed with zero findings. The locked
offline all-features Cargo metadata contains five workspace packages and 234
third-party packages, all with license metadata. This is an inventory
precheck, not verification of bundled notices or complete license obligations.

## Remaining boundaries

Image cleanup and available package corrections preceded the candidate-only
publication above; both base architectures had zero default SSH keys across
all layers in the owning WP-004 checks. Further security remediation,
first-party/upstream inventories, license/notice review,
signatures and notarization, actual fixed-artifact install/upgrade/rollback/
uninstall, native Mac/mobile journeys, Mission Control/G10, and sustained use
remain required. Existing user environments and installed services were not
stopped or replaced by these probes.

The in-container Codex updater decision is pending: it conflicts with the
image-only version contract. Both the explicit command and the opt-in
`agents.codex.auto_update` path use that updater; automatic updating defaults
to disabled. No updater implementation or contract was changed here.
