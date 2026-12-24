---
id: SPEC-PLATFORM-002-DOCUMENTATION
aliases: []
type: spec
title: README, documentation, claims, and visual system
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-12-24'
implements:
- FR-PLATFORM-001-SCOPE
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- HLR-PLATFORM-006
- HLR-PLATFORM-007
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-SEC-003
interfaces:
  provides: [IFC-PLATFORM-PUBLIC-CONTENT-001]
  consumes: []
related_adrs: [ADR-001, ADR-003, ADR-005, ADR-014, ADR-015, ADR-016, ADR-017]
---

# SPEC-PLATFORM-002-DOCUMENTATION: README, documentation, claims, and visual system

## Overview

The README is the concise front door for the final Spacesuit product, not a
temporary roadmap, feature inventory, or miniature copy of the reference
material. It must make the core benefit compelling and understandable, lead a
developer to a real first session, and route every deeper decision to a focused
page. It contains no project-maturity note or maturity legend. The
public-content manifest keeps claims, ownership, evidence, examples, and visual
assets coherent across the README, documentation, and the `spacesuit.dev`
website.

Spacesuit is positioned as the workspace coding agents work in, not another
interface to work in: it equips the agent for the project, applies the access
the owner sets, and keeps the same work reachable as the owner changes
interface. It complements the official Codex clients rather than replacing
them.

The canonical identity copy is exact:

- Product name: `Spacesuit`.
- Headline: `Equip your agents. Set the rules. Pick up anywhere.`
- Subline: `Change your interface, not your workspace.`

The canonical relationship vocabulary is also fixed:

- **Mission Control** is the owner-facing operating experience across local
  and remote surfaces. The owner defines the mission and outer authority,
  observes execution, and directs, steers, interrupts, or stops the agent.
- **Radio** is the optional communication medium that extends that relationship
  through a provider. Slack is the first transport.
- Mission Control is not a component, daemon, protocol, security principal,
  hosted control plane, or renamed Radio module. Radio itself holds no
  configuration, grant, approval, secret, or environment-lifecycle authority.
  Remote launch and lifecycle controls use the optional, locally enabled
  Runtime Controller under `FR-RADIO-003-AUTHORITY`.
- This vocabulary belongs in focused documentation and other contexts where it
  improves understanding. The root README need not introduce or feature it.

README, documentation, social metadata, and the website may compose
these elements for layout but may not paraphrase or replace them without a
versioned public-content contract change.

## Public interfaces

- Provides: `IFC-PLATFORM-PUBLIC-CONTENT-001`.
- Consumes: active scope, requirement, gate, platform, security, CLI,
  configuration, and machine-output contracts.

## README editorial contract

The README uses this order and purpose:

1. **Quick introduction:** the full logo (symbol and wordmark) in its light and
   dark versions, the exact headline and subline, the license, CLI language,
   and supported-platform badges, one short benefit-led paragraph that says
   "coding agents", names the official Codex clients, Slack, and VS Code, says
   that agents can share one environment's state or each get a fresh one and
   can ask each other questions in Slack when collaboration is enabled, and
   links to the documentation index and the project site, `spacesuit.dev`,
   and one launch transcript captured from a real `spacesuit launch` run.
2. **What Spacesuit does:** concise user benefits, led by picking up the same
   work anywhere: the official Codex clients, the owner's phone through Codex
   Remote, and Slack, which notifies the owner when an agent needs an answer or
   an approval, without a public endpoint, VPN, port forwarding, or Spacesuit
   cloud service. The other benefits cover the following choices.
   - Tasks in one environment share writable files and running services.
     A fresh environment starts from the project's selected source. The
     developer can open either workspace in VS Code.
   - On Docker Desktop, tasks in one environment can share an optional
     private Docker engine. Native Fresh launches from Slack require it off.
   - With collaboration enabled, agents on the same project can agree on an
     interface in a Slack discussion and implement it in separate workspaces.
   - The project defines its tools and selected skills. Local launch and
     reconnect copy personal Codex instructions by default.
   - The owner controls outside access and removes the environment to clean up.
3. **What carries across interfaces:** the same workspace; the same Codex
   thread, never rebuilt from Slack history or replayed prompts and without a
   promise of simultaneous connections; and the requirement that the computer
   running the environment stays reachable.
4. **How Spacesuit works:** three short steps covering `spacesuit.yaml`,
   creation and verification of the environment, and the official Codex, VS
   Code, phone, or Slack entry paths. It preserves the exact official-Codex and
   no-host-fallback boundary, states that the starter configuration's
   container-engine access is broad and that Docker Desktop can give the
   project its own private engine instead, and links to the full
   architecture documentation.
5. **Get started:** channel-neutral verified installation guidance, the
   canonical `doctor inspect`, `init`, `policy`, and bare `spacesuit` path, and
   links to the complete first-project, Slack, and configuration guides.
6. **Documentation:** a curated set of core destinations plus the complete
   task-oriented documentation index. Specialized mechanics, including
   Docker, Kubernetes targets, headless work, operations, Mission Control, and
   Radio, remain in focused pages rather than expanding the root narrative.

The README routes Slack setup to the focused Radio and Slack guide. It does not
advertise Matrix or another provider as v1 behavior or expand the root
narrative into provider, protocol, setup, or security mechanics.

Public writing uses plain English and ordinary punctuation. Manifest-declared
public prose and text-bearing graphics contain no Unicode em dash (`U+2014`)
or encoded HTML equivalent.

The license footer follows these six sections. The full logo and the three
badges are the only header images, and the badges are repository-local images
that load nothing from an external service. At most one other neutral
responsive product or architecture visual may be added when it materially
clarifies the core story; a visual that makes Mission Control, Radio, a
provider, or another specialized capability the dominant message belongs in
focused documentation instead.

The README and website may describe hosting on the owner's existing
Kubernetes cluster under WP-026. They exclude named capability profiles,
product-managed internal clusters and recursive managed Spacesuit nesting
from v1. The README does not use a maturity callout,
status badge, or status legend; the license, CLI language, and
supported-platform badges state facts, not maturity. Before G9 it remains a
ratified target-state contract; G9 must prove every release claim rather than
adding public maturity annotations.

## Documentation information architecture and ownership

| Required page or page group | Accountable work package |
| --- | --- |
| `README.md` | WP-000 authors the target contract; WP-017 becomes the sole release synchronizer |
| `docs/getting-started/macos.md` | WP-014 |
| `docs/getting-started/windows.md` | WP-015 |
| `docs/getting-started/first-project.md` | WP-005 |
| `docs/concepts/how-it-works.md` | WP-003 |
| `docs/concepts/mission-control.md` | WP-000 authors the target concept; WP-017 synchronizes release claims |
| `docs/concepts/environments-and-state.md` | WP-005 |
| `docs/concepts/capabilities-and-authority.md` | WP-009 |
| `docs/concepts/codex-boundary.md` | WP-006 |
| `docs/concepts/radio.md` | WP-020 |
| `docs/guides/custom-environment.md` | WP-004 |
| `docs/guides/workspaces.md` | WP-005 |
| `docs/guides/auth-and-git.md`, `files-environment-and-skills.md` | WP-008 |
| `docs/guides/host-integration.md` | WP-009 |
| `docs/guides/network-control.md` | WP-010 |
| `docs/guides/docker-and-registry.md` | WP-011 |
| `docs/guides/kubernetes-targets.md` | WP-012 |
| `docs/guides/headless-and-pools.md` | WP-013 |
| `docs/guides/radio-and-slack.md` | WP-020 |
| `docs/reference/cli.md` | WP-003 |
| `docs/reference/configuration.md` | WP-002 |
| `docs/reference/platform-matrix.md` | WP-017 |
| `docs/reference/machine-output.md` | WP-007 |
| `docs/reference/state-and-files.md` | WP-016 |
| `docs/operations/doctor-and-diagnostics.md`, `recovery.md`, `update-and-rollback.md`, `cleanup.md`, `troubleshooting.md` | WP-016 |
| `docs/security/model.md`, `authority-guarantees.md` | WP-009 |
| `docs/security/limitations.md`, `reporting.md` | WP-017 |
| `docs/project/contributing.md`, `release-evidence.md` | WP-017 |
| `docs/assets/PROVENANCE.md` and editable/exported asset trees | WP-000 initially; WP-017 becomes the sole release auditor |
| The website: `site/pages/`, the home page component and `site/media/diagrams/` | WP-027 |

Each package may change only the page paths it owns. A cross-cutting README or
shared-asset effect is a typed claim delta in the package report. WP-017
aggregates those frozen deltas, updates the shared surfaces, and rejects any
orphaned claim or page. The manifest records WP-000 ownership during baseline
authoring and explicitly migrates README and release-asset ownership to WP-017
at release-candidate freeze; the two are never simultaneous owners.

## Canonical public claim map

| Claim ID | Meaning | Owner | Required evidence |
| --- | --- | --- | --- |
| `CLAIM-PRODUCT-PROMISE` | `Spacesuit`, the headline `Equip your agents. Set the rules. Pick up anywhere.`, and the subline `Change your interface, not your workspace.` | WP-000 | G0, G9 |
| `CLAIM-MISSION-CONTROL` | The owner defines the mission and outer authority and can observe, direct, steer, interrupt, and stop Codex through applicable local or Radio surfaces without making Mission Control a hosted service or expanding Radio authority | WP-000 | G0, G1R, G9 |
| `CLAIM-PRODUCT-WORKSTATION` | A fully equipped, reproducible development workstation | WP-004 | G2, G3, G9 |
| `CLAIM-OFFICIAL-CODEX-BOUNDARY` | Official native Codex with matching environment-side harness and no private protocol | WP-006 | G1, G2, G3, G9 |
| `CLAIM-EXPLICIT-AUTHORITY` | Hierarchical configured authority is compiled, reported, and verified | WP-009 | G5, G9 |
| `CLAIM-MANAGED-WORKSPACE` | Independent managed Git workspaces and durable lifecycle | WP-005 | G2, G3, G4, G9 |
| `CLAIM-DOCKER-ENGINES` | Explicit raw host-engine and environment-private-engine development | WP-011 | G6, G9 |
| `CLAIM-EXTERNAL-KUBERNETES` | Governed external Kubernetes development-target access qualified with k3d | WP-012 | G7, G9 |
| `CLAIM-HEADLESS-CONCURRENCY` | Headless execution and independent concurrent revisions | WP-013 | G8, G9 |
| `CLAIM-OPERATIONS-RECOVERY` | Doctor, recovery, update, export, and ownership-safe cleanup | WP-016 | G4, G9 |
| `CLAIM-NATIVE-MACOS` | Native Apple Silicon and Intel macOS support | WP-014 | G2, G9 |
| `CLAIM-NATIVE-WINDOWS` | Native Windows 10 x64 support without WSL-only invocation | WP-015 | G3, G9 |
| `CLAIM-SLACK-RADIO` | Slack-first message turns, final-response questions with reply-as-resume, native steer/interrupt, exact-job cancellation, attachments, notification, and recovery | WP-020 | G1R, G2, G3, G4, G8R, G9 |
| `CLAIM-SLACK-PRIVACY-BOUNDARY` | Host-only tokens and explicit Slack provider/non-E2EE limitations | WP-020 | G4, G8R, G9 |
| `CLAIM-OPEN-LOCAL-CORE` | Complete Spacesuit-owned v1 behavior in the open local core without a Spacesuit cloud service | WP-017 | G9 |
| `CLAIM-AGENT-COLLABORATION` | Optional same-project agent discovery and owner-visible agent discussions through the Slack provider | WP-022 | G11, G9 |

Each claim record names its requirement references and immutable evidence
patterns in `IFC-PLATFORM-PUBLIC-CONTENT-001`. The table defines editorial
ownership; it does not relabel work-package contributions to a gate.

The root README publishes only `CLAIM-AGENT-COLLABORATION`,
`CLAIM-DOCKER-ENGINES`, `CLAIM-EXPLICIT-AUTHORITY`, `CLAIM-MANAGED-WORKSPACE`,
`CLAIM-NATIVE-MACOS`, `CLAIM-NATIVE-WINDOWS`, `CLAIM-OFFICIAL-CODEX-BOUNDARY`,
`CLAIM-OPERATIONS-RECOVERY`, `CLAIM-PRODUCT-PROMISE`,
`CLAIM-PRODUCT-WORKSTATION`, and `CLAIM-SLACK-RADIO`. The supported-platform
badge carries the two platform claims, the cleanup benefit carries only
the removal part of `CLAIM-OPERATIONS-RECOVERY`, and the private-engine
benefit and sentence carry only the environment-private engine part of
`CLAIM-DOCKER-ENGINES`. The root gives Slack and
collaboration concise benefits and routes their mechanics to focused
documentation. Every other claim is sourced from its focused page and is
reachable through the documentation index; completeness does not require
duplicating those details in the README.

## Visual asset family

The required family contains a primary mark with scalable source, optional
wordmark treatment, focused Mission Control and architecture graphics with
narrow responsive exports, a focused Radio flow graphic, a GitHub/social
preview, favicon-ready exports, the README's license, CLI language, and
supported-platform badges, and tested terminal captures when a real workflow
exists. A comparison graphic is used only when it conveys more than a
short table. Specialized graphics live with their corresponding documentation
unless a neutral visual materially improves the concise README story.

Marks and diagrams prefer editable vector or code-native sources. Every asset
records source and export digests, export settings, color tokens, fonts and
licenses, authorship, tool/model/version and prompt metadata where applicable,
human edits, purpose, meaningful alt text or an explicit decorative role, and
light, dark, narrow, wide, and social render evidence as applicable. Text baked
into raster exports must remain legible, and optimized exports must not replace
the editable source.

## Detailed behavior

1. Validate the manifest before rendering or publishing any public surface.
2. Validate stable IDs, unique paths and anchors, one owner, requirement refs,
   required gate refs, example contract versions, and asset provenance.
3. Build the README and documentation tree and resolve every local link,
   anchor, image, download, and navigation edge.
4. Execute every runnable CLI and configuration example on its declared
   platform; reject conceptual output presented as a successful transcript.
5. Render Markdown and graphics in light, dark, narrow/mobile, and wide layouts
   and inspect content order, clipping, contrast, keyboard access, text size,
   and alt behavior.
6. Compare every release claim with the accepted requirement and gate evidence.
   The lack of a public maturity note never waives this internal check.
7. Treat the README as the canonical product overview. The website may be more
   expansive, but it must consume the same claim and asset records.

## Data contracts

- `IFC-PLATFORM-PUBLIC-CONTENT-001` owns the versioned manifest schema.
- Editable visual sources and public exports live in declared repository paths;
  `docs/assets/PROVENANCE.md` is the human-readable provenance index.
- Claim records contain only IDs and evidence pointers, never private content.

## Error handling

Use the stable `DOC_*` errors in the interface. Any invalid manifest, stale
example, broken path, inaccessible asset, missing ownership, missing evidence,
or divergent public surface blocks the owning package and G9.

## Failure modes and recovery

- Broken generated references are regenerated from the frozen contract, not
  hand-patched independently.
- A moved page or asset requires an explicit manifest migration and inbound
  link update; silently leaving a dead path is invalid.
- A claim ahead of evidence is corrected or held from release. A public
  maturity label is not introduced as a workaround.
- An asset with incomplete source or provenance is replaced or completed; an
  unverifiable export cannot ship.

## Security considerations

Public examples use synthetic identifiers and secrets. Asset sources, metadata,
SVGs, archives, external links, fonts, and generated files receive license,
payload, script, network-reference, secret, and prohibited-content scans.

## Observability

The release report records manifest and asset digests, link/example results,
claim-to-evidence bindings, render screenshots, accessibility findings, and
page/asset ownership. It never records Slack content or user project data.

## Test hooks

- Fixed manifest ordering and content digests.
- Local broken-link, duplicate-ID, orphan-claim, invalid-owner, stale-example,
  missing-alt, missing-provenance, external-resource SVG, and surface-divergence
  fixtures.
- Deterministic narrow and wide viewport render definitions.
