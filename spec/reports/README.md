# Specification and gate reports

The owner-directed 2026-08-24 usable-project amendment is the current G0
contract. It supersedes the earlier baseline wherever that baseline allowed a
schema-only result without a working project build, remote workspace, complete
projection realization, lifecycle commands, actual VS Code Dev Containers
entry, or Spacesuit self-host development. Its concise current manifest lives
under `gates/G0/revisions/005/acceptance-manifest.yaml`. A later gate cannot be
described as accepted before its current prerequisite chain and exact verdict
pass.

Report ownership is intentionally narrow:

- `work-packages/WP-NNN/` belongs only to that work package. It contains the
  independently authored, secret-free validation summary and any reproducible
  generated evidence for the package's declared cells.
- `gates/GN/` belongs only to the `report_owner_work_package` declared for that
  gate in `spec/system/gates.yaml`. It aggregates completed package
  reports and contains the product owner's authored verdict.
- `spec/reports/optional-evaluations/WP-NNN/` belongs only to that
  separately activated optional evaluation. WP-018 therefore writes retained
  evidence and its bounded verdict only under
  `spec/reports/optional-evaluations/WP-018/`. Optional evidence can
  never appear under `work-packages/` or `gates/`, and no required package or
  gate may consume it as required evidence.

Raw local-authoring logs, private tool provenance, and other local-only inputs
are not tracked here. Generated files are regenerated
from canonical artifacts rather than hand-edited. An owner verdict is an
authored record, not generated output. Once a report revision is accepted, its
exact contents are immutable; a correction must publish a new revision that
identifies the report it supersedes.

Required release-gate evidence and optional candidate-evaluation evidence use
the separate scopes above. An optional evaluation cannot satisfy, reopen,
weaken, or block a required gate, and its failure is not a v1 release failure.

## Quick macOS testing budget

The owner authorized at most USD 20 total for quick GitHub-hosted macOS smoke
checks across all remaining work packages. Each run is limited to the existing
Cargo acceptance commands on Apple Silicon and Intel, with an eight-minute
timeout per cell and no automatic retry. Package reports record billed duration
and cumulative estimated cost. Full-scale macOS qualification runs later on
the owner's physical Mac under WP-014.

Through WP-005, GitHub reports USD 0.00 billable. Conservative rounded
public-rate accounting is USD 0.98, leaving at least USD 19.02 under the cap.
