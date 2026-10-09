# Spacesuit agent guide

This file governs how agents work in this repository. It does not define the
Spacesuit product.

## Sources of truth

- `spec/` is the canonical product contract. Read the relevant artifacts
  directly; do not restate product requirements, architecture, gates,
  testcase details, or work-package status here.
- `spec/_generated/` contains disposable derived views, never authored truth.
- Track and review all authored `spec/` files in this repository, including
  draft packages and concise evidence. specification tooling tooling is not part of this
  repository. Keep `spec-tools/`, `.skills/`, `bin/spec-tools`, `.github/spec-tools/`,
  and `.github/spec-tools-policy.yml` local and ignored; never stage or commit
  them. They are optional local files: a checkout without them has no specification tooling
  tooling, and one that needs it copies them from a checkout that has them.
  Generated views, caches, credentials, and bulk raw evidence remain untracked.
- Validate the canonical specification in the same checkout as the code.
  Record the checkout revision and preserve local amendments. Do not fetch
  from a separate specification repository or introduce a spec revision pin.
- Consult `spec/README.md` for the specification tree's current lifecycle and
  storage policy.
- If canonical artifacts conflict, stop and report the exact conflict. Do not
  choose one silently or weaken an invariant to continue.

## Applying specification tooling

Use the applicable specification tooling skills under `.skills/` and follow each selected
skill's complete instructions. Apply them proportionally:

- For a bounded amendment to an existing work package, use the simple-feature
  path, edit only directly affected artifacts, and run focused validation while
  drafting.
- Use `spec-decompose` only when the approved change actually creates or alters
  module boundaries, ownership, data of record, or interface seams. Exercising
  several existing modules in one journey does not by itself require
  decomposition.
- Use `spec-artifacts` as guidance for the specific artifact types being
  created or changed; its catalog is not a mandate to touch every category.
- Use focused `spec-validate` checks during authoring and the full validation
  required by the applicable workflow before implementation or review.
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

## Communication

- Lead with the outcome and keep progress updates concise.
- State assumptions and blockers concretely. Ask before any material scope,
  architecture, security, interface, or resource-footprint expansion.
- At handoff, list the files changed, validation performed, remaining manual
  steps, and any claim that is still unproven.
