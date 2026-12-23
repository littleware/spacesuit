# Spacesuit agent guide

This file governs how agents work in this repository. It does not define the
Spacesuit product.

## Sources of truth

- `spec/` is the canonical product contract. Read the relevant artifacts
  directly; do not restate product requirements, architecture, gates,
  testcase details, or work-package status here.
- `spec/_generated/` contains disposable derived views, never authored truth.
- Track and review all authored `spec/` files in this repository, including
  draft packages and concise evidence. Keep local tooling, generated views,
  caches, credentials and bulk raw evidence untracked.
- Validate the canonical specification in the same checkout as the code.
  Record the checkout revision and preserve local amendments. Do not fetch
  from a separate specification repository or introduce a spec revision pin.
- Consult `spec/README.md` for the specification tree's current lifecycle and
  storage policy.
- If canonical artifacts conflict, stop and report the exact conflict. Do not
  choose one silently or weaken an invariant to continue.

## Working with Guiderail

Use the Guiderail skill for requirements, design and verification. For an
existing change, inspect the affected requirements, design, test cases and
product tests together. Keep the amendment proportional to the behavior
being changed. Preserve earlier decisions and identify unproven obligations.

When the checkout has `spec/project.toml`, inspect the relevant scope with
`guiderail related` and `guiderail plan`. Follow the project's approval and
evidence rules. Run the product tests and use the recorded results to verify
the change. A successful build alone cannot establish acceptance.

If the manifest is missing, report that Guiderail cannot evaluate that
checkout. Preserve the existing source, review its contracts directly and
run the native checks. Do not initialize or migrate a repository, replace its
requirements or claim Guiderail acceptance to work around a missing manifest.

- For a bounded change, edit only directly affected artifacts. Revisit
  decomposition only when the approved change alters module boundaries,
  ownership, the data of record or an interface.
- A provisional feasibility mechanism belongs in the feasibility work package
  and its direct test intent. Promote it into the production contract only
  after evidence exists and the owner approves that separate change.

A search result is an impact candidate, not permission to edit every matching
file. If a bounded change appears to require a new interface, production
architecture decision, or broad downstream synchronization, first present the
exact proposed expansion and wait for owner direction.

## Scope and sequencing

- For existing work, begin with the work-package registry, the assigned
  `spec.md`, `plan.md`, and `tasks.md`, and their direct requirement and testcase
  references. Expand reading only when a concrete dependency or contradiction
  requires it.
- Do not implement before the canonical package and gate artifacts say the work
  is eligible. Specification drafting is not implementation authorization.
- Work on one coherent work package at a time. Do not mix unrelated behavior,
  cleanup, documentation, or refactoring into its branch or pull request.
- Record a newly discovered assumption only when it materially changes scope,
  behavior, security, interfaces, acceptance criteria, or ownership.
- Preserve unrelated user changes and work around a dirty worktree. Never
  rewrite, discard, or clean up work whose ownership is uncertain.

## Simplicity and resource discipline

Architecture, design, and code must be clean, cohesive, explicit, idiomatic,
and easy to reason about. Choose the least complex solution that fully
satisfies all functional, correctness, security, reliability, operability, and
performance requirements. Never remove necessary validation, error handling,
safety, or durability merely to reduce code. Every added component,
abstraction, dependency, process, or store must be justified by a current
requirement; cleverness and speculative generality are defects.

- Prefer the smallest coherent change that satisfies the accepted contract.
  Do not add speculative processes, services, stores, abstractions,
  compatibility layers, dependencies, generators, or evidence systems.
- Use GitHub Actions minutes only when the required work cannot be done
  locally at all. Run builds, tests, validation, packaging, and other checks
  locally whenever they can produce the required result. Convenience, speed,
  parallelism, or repeating local checks do not justify hosted runs. When a
  hosted run is unavoidable, run only the necessary jobs.
- A feasibility screen defaults to no production code. Add a disposable probe
  only when the approved test cannot be completed with existing product and
  upstream surfaces, and obey the package's explicit size and retention limits.
- Before any nontrivial implementation or generation step, sanity-check its
  expected authored files, first-party code, processes, retained storage, and
  cleanup. If the footprint is surprising or disproportionate to the requested
  outcome, stop before creating it and ask the owner.
- Never create a bespoke bulk evidence corpus. Retain only the concise evidence
  required by the owning testcase or work package; ordinary build caches remain
  disposable and are not evidence.
- Use the implementation languages, dependencies, and runtime boundaries from
  the canonical contract rather than duplicating those rules here.

## Validation and evidence

- Validate in proportion to the stage: focused checks while drafting, targeted
  tests while implementing, and the package's complete acceptance commands
  before completion.
- Tests assert the current contract. Do not preserve discarded implementation
  names, obsolete fields, old commands, or abandoned architectures solely to
  prove they remain absent. Negative tests are appropriate only for a current
  accepted input or security boundary and must be phrased in terms of current
  behavior.
- Prove the requested user-visible behavior, not merely an intermediate
  handshake, process start, port open, or successful command exit.
- Record exact commands and concise outcomes. Keep secrets, credentials, user
  content, private paths, raw transcripts, and unnecessary binaries out of
  logs, reports, fixtures, and generated artifacts.
- A failed or unverifiable required behavior is a visible blocked or failed
  result, not permission to add an unapproved fallback or reduce the claim.

## Repository practice

- Never commit directly to `main`.
- Keep branches, commits, and pull requests narrowly scoped and reviewable.
- Do not name, reference, link to, import from, copy, or preserve branding,
  code, fixtures, identifiers, URLs, artifacts, or history from any predecessor
  or unrelated product. Project-wide content and filename scans must remain
  free of such references.
- Do not stage or commit generated, ignored, temporary, credential-bearing, or
  bulk evidence files unless the canonical package explicitly owns them.
- Use recoverable, ownership-proven cleanup and remove only resources created
  by the current task.

## Releases

Use the [Spacesuit release skill](.agents/skills/spacesuit-release/SKILL.md)
to preview, start or resume a release. The [release guide](release/README.md)
describes the shared workflow and the owner's publication review.

## Source builds and upgrades

- Track each production fix in a focused PR, including fixes discovered
  during local builds or upgrades. Keep its requirements, tests and
  documentation together. Respect restrictions on publishing local work.
  If a fix stays local, state that explicitly and retain its source.
- Record the installed source revision, PRs, artifact digest and verification
  result for each component. Distinguish local integration, installation and
  a verified merge into the target repository's default branch.
- Before replacing a local source build, follow [the upgrade
  checks](release/README.md#replacing-a-local-source-build). Run
  `python3 -B release/check_local_upgrade.py` on a clean checkout of the
  current upstream main. Include separately managed components. Resolve
  every missing or conflicting patch and unknown revision before proceeding.
- Confirm the merged tree on GitHub. Rebuild from that revision and test
  the affected operations on retained projects. Preserve rollback artifacts
  and avoid disrupting active work. Report exactly what was installed.

## Communication

- Lead with the outcome and keep progress updates concise.
- State assumptions and blockers concretely. Ask before any material scope,
  architecture, security, interface, or resource-footprint expansion.
- At handoff, list the files changed, validation performed, remaining manual
  steps, and any claim that is still unproven.
