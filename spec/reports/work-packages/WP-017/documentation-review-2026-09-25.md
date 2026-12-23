# Documentation review and publication handoff

Checkpoint K, September 25, 2026. The native source remains
`935a78753ba3439d23568f4fa6305d6b3ddf3b75`; subsequent evidence and documentation
commits do not replace its fixed artifacts. Exact identities and the available
Windows, hosted Mac and local-image outcomes are in the
[fixed-artifact report](fixed-artifacts-2026-09-25.md).

## Documentation review

The [Desktop cleanup instructions](../../../../docs/operations/cleanup.md#codex-desktop-connections)
cover the manual removal of saved connections and sidebar projects. Automatic
cleanup remained deferred for this candidate.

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
artifacts, identify that exact cohort, record the remaining acceptance
verdicts, and publish verified packages,
images, notices, corresponding source and attestations together. No GitHub
release or final image alias was published during this documentation step.
