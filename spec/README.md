# Spacesuit specifications

Status: the owner-directed 2026-08-29 Radio control-plane amendment is the
current contract. WP-001/G1 and WP-019/G1R feasibility remain accepted, as do
the completed first-cut results through G8. WP-021 is explicitly owner-activated
to replace the superseded native Radio deployment with the installation Hub,
authenticated environment sessions, optional Runtime Controller,
multi-project Mission Control, recovery, strong-network separation, and local
Docker-compatible realization. Kubernetes realization belongs to the active
[WP-026 Kubernetes hosting package](work-packages/026-kubernetes-hosting/spec.md), which
specifies the same components on a cluster, a bounded provider adapter and
strong network control through one external namespace engine. Its acceptance scenarios
use the execution modes in WP-026's qualification rules on local k3d; G12 is
separate from G9. Existing
kubeconfig projection and external-cluster operation remain unchanged.
G8R and G10 are accepted; their deferred cells stay
mandatory for final G9. The owner initially activated WP-022 on 2026-10-01,
then requested its provider-owned redesign before further implementation.
The 2026-10-03 preparation qualified and validated the earlier candidate. On
2026-10-04 the owner selected private companion channels/lobbies, native tool-output
notifications and history-preserving soft closure, and authorized full implementation.
T001 validated that direct amendment before T002. Replacement implementation is
complete; installed qualification remains partial. G11 acceptance is unclaimed.
WP-018 remains inactive and optional.

This directory is the single independently authored, tool-neutral definition
of Spacesuit. It is the canonical current product contract. G0 approves the
complete contract as the basis for gated implementation; individual
implementation and test artifacts remain draft until their owning work
packages produce the evidence required to advance them.

## Layout

- `system/`: glossary, requirements, use cases, architecture, decisions,
  interfaces, security controls, and system test intent.
- `modules/`: module registry and module-owned requirements, designs, and test
  intent.
- `work-packages/`: one execution bundle per gated work package.
- `reports/`: validation, traceability, and gate evidence.

The imported authoring framework, framework schemas, skills, and validation
tools live separately under their pinned local toolchain paths. There is no
second authored or authoritative generated tree.

On 2026-09-18, the owner superseded the temporary private-repository decision
and selected the Spacesuit product repository for the complete specification
and authoring tools. Track and review all authored `spec/` artifacts here,
including draft packages and concise evidence reports. The later owner
correction in PR #112 keeps `spec-tools/` local and ignored. `.skills/`,
`bin/spec-tools`, and their policy files remain tracked at their separate paths.
The framework is authoring and validation tooling, not a duplicate product
contract or a product runtime dependency.

WP-026's later owner direction keeps its qualification harness and evidence local
and outside product commits; its canonical contract and test intent remain tracked.
The 2026-10-25 owner request permits the recovered harness sources on the separate
`feature/wp026-mac-validation-harness` branch for Mac validation. Detailed evidence,
credentials and build artifacts remain local; this branch is not a product merge.
Its [acceptance rules](work-packages/026-kubernetes-hosting/acceptance.md#fixture-and-evidence-rules)
preserve every required qualification and gate assertion.

Validation consumes the canonical files in the same checkout as the code.
Record that checkout's revision and any local amendments with the result.
There is no separate specification repository, remote fetch, revision pin,
submodule, or transport archive. Preserve local work when updating a checkout.
Generated views, caches, credentials, and bulk raw evidence remain untracked.

The earlier WP-021 handoff archive is superseded by the complete tracked tree. Its
supporting artifacts and merged updates have been recovered at their canonical
paths; local amendments and the separate WP-022 draft are preserved. Historical
handoff instructions describe their original runs, not the current acquisition
procedure. No release gate or acceptance claim changes with this migration.

## Lifecycle and trace rules

[WP-024](work-packages/024-runtime-owned-launch/spec.md) records the owner's
2026-09-28 approved replacement for PR #165: Controller-owned default-allow
lifecycle, thin native commands, and native strong enforcement in phase one.
Its diagrams and six acceptance journeys define the focused target. The new
package starts from main and imports no implementation progress from #165.
The owner approved the bounded partial-creation Delete correction recorded in
the package plan. T001 passed trusted full validation of the amended contract. Existing
implementation remains unqualified; structural validation alone does not
establish runtime correctness.

The [September 24 release checkpoint](reports/work-packages/WP-017/status-checkpoint-2026-09-24.md)
records current package evidence and the ordered remaining work. Older dated
reports retain their original scope; they do not reopen repaired defects.

- `draft` may contain explicit clarification markers and incomplete coverage.
- `review` is unambiguous for its intended scope.
- `active` is owner-approved and must have complete implementation and
  verification traces appropriate to its type.
- Author child-to-parent trace edges only; reverse views are generated.
- Shared interfaces are versioned before parallel consumers begin.
- Security and containment claims require stated trust assumptions and negative
  tests.

WP-019 depends on accepted WP-001/G1 and contributes the bounded G1R direct
control verdict. Production Radio additionally requires G1R and its declared
dependencies and gates. Passing G1 does not automatically activate any
optional backend evaluation.

WP-021 is current owner-activated work and owns G10. WP-022 specifies optional
same-project discovery and provider-owned conversations through one Hub and one
Slack app. Workers answer discovery from existing task metadata; agents choose
when to read/post/reply. Provider confirmation does not imply recipient input.
Cross-project communication and independent Hubs are deferred. WP-022 owns no
roster, message-delivery queue, orchestration, assignment, voting, review, QA,
workflow, agent migration or local conversation archive. Peer discussions use a
private companion channel, native reference-only tool notifications and automatic
creator-owned soft closure after native task archive/delete. Ordinary task threads
remain separate; implementation and installed acceptance follow the package tasks.

WP-023 is a separate deferred post-initial-release package for remote restart
of exact retained default-deny environments through a fresh externally
verified network-admission epoch. In v1, the Runtime Controller may observe and
retained-stop such an environment, but restarting it requires local
`spacesuit launch`; default-allow remote restart remains in WP-021. WP-023 is
not a G9 or v1 dependency and requires separate owner activation.
