# Spacesuit 0.1.0 release notes and publication handoff

Checkpoint K, September 25, 2026. This is a draft for the local candidate,
not a published release announcement. The native source remains
`935a78753ba3439d23568f4fa6305d6b3ddf3b75`; subsequent evidence and documentation
commits do not replace its fixed artifacts. Exact identities and the available
Windows, hosted Mac and local-image outcomes are in the
[fixed-artifact report](fixed-artifacts-2026-09-25.md).

## Draft release notes

Spacesuit provides a project-defined development environment for official Codex,
with local CLI/Desktop access and optional Slack Mission Control. This
candidate incorporates the completed Windows and physical Mac repair work:

- Network admission discovers the environment's interfaces and verifies the
  accepted policy without assuming one machine's interface names.
- Codex can be updated in the retained environment. The updater defers while
  Codex processes are active; it does not require a new environment image.
- Managed resume and reconnect preserve the task's saved permissions. Recovery
  accepts the healthy current server instead of rejecting a stale observation.
- Slack Fresh creation supports failure/retry/cancellation. Settings, formatted
  replies, attachments and active-reply recovery have completed live checks.
- Stop/Delete no longer wait for active tasks or archived task history to finish.
  They retain ownership checks and recovery of interrupted cleanup.
- Removal retires Spacesuit-owned local SSH and Desktop setup declarations while
  preserving manually supplied entries. Local SSH preparation exits before
  OpenSSH carries the connection, so it does not keep the native executable open.
- Native packages and all three runtime images include the reviewed third-party
  notices and dependency inventories.

Runtime images use Chainguard Wolfi. Custom Dockerfiles that install packages
with Debian `apt` commands need corresponding `apk` changes when adopting this
base. Existing local-only image use remains the selected distribution mode.

### Known issue: saved Desktop connections and projects

Saved Codex Desktop connections and sidebar projects can remain after their
container is removed. Automatic registration stays enabled; automatic cleanup
of saved entries is owner-deferred until a suitable programmatic operation is
available and does not block this release. Complete Spacesuit's native
declaration cleanup, then delete the stale connection in Desktop and any
obsolete project that remains. Follow the
[cleanup guide](../../../../docs/operations/cleanup.md#codex-desktop-connections)
and wait for each Desktop deletion to finish before starting another. This
manual workaround does not prove automatic saved-entry cleanup.

## Documentation review

The release-evidence page now describes the actual Wolfi runtime, completed
Windows journeys, bounded Apple Silicon/OrbStack evidence, and the selected
local artifacts. It separates hosted unsigned Mac prechecks from retained
final packages and keeps the owner's deferrals visible.

Three existing prose passages in the engine and Slack guides receive only
punctuation corrections required by `TC-ACC-PLATFORM-002`; their product
behavior and page ownership are unchanged. The existing public-content
fingerprint is refreshed for the declared pages and assets. No new public
page, claim, interface, build job or runtime code is introduced.

Schema validation also found an existing invalid `basis` value on
`CLAIM-EXTERNAL-KUBERNETES`: `production-kubeconfig-path-and-two-phase-qualification`.
The closed schema allows only `ratified-target-contract` or
`accepted-release-evidence`. The record now uses `ratified-target-contract`,
consistent with the other final-product claims while G9 remains unaccepted.
Its requirement and G7/G9 evidence bindings are unchanged; G7's accepted
contribution is preserved and no release verdict is promoted.

The public-content manifest validates against its existing JSON schema.
The 43 declared pages pass 202 local page/image path checks and their one local
Markdown anchor check. All 51 declared page/asset paths pass the public
punctuation scan. Recomputing the contract's content-revision algorithm yields
`sha256:d6318d088176dbf2e2274cd50c0d8f13fe821d1b3a9394186b33d5dd0fac4f5b`,
now recorded in the existing manifest. Final specification validation and its
exact revision are recorded with this report's pull request. These static checks
do not claim a new clean-host walkthrough, visual/accessibility qualification,
published download test or final release acceptance.

## Publication handoff

The [ordered ledger](status-checkpoint-2026-09-24.md) remains the single list of
open work. J and K cannot be marked complete by publishing the unsigned local
candidate: signing/notarization, retained final cross-platform artifacts and
public distribution are still open. Remaining physical/mobile/security cells,
GPU execution, the older sustained-use criteria and simultaneous installations
using one Slack app keep their recorded owner-deferred scope.

When those boundaries are resolved, select and qualify the actual final
artifacts, replace this draft's candidate identity with that exact cohort,
record the remaining acceptance verdicts, and publish verified packages,
images, notices, corresponding source and attestations together. No GitHub
release or final image alias was published during this documentation step.
