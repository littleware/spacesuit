# Workspace module

This module owns managed Git workspace identity and state at `/workspace`, the
configured repository identity, remote clone and ref acquisition, empty local-
only repository initialization with push disabled, and workspace reuse,
recreation, reset, inspection, export, recovery, and retention behavior.

Its records of truth are `WorkspacePlan`, `WorkspaceState`, creation selectors,
materialization receipts, and export/recovery manifests. It never binds, copies,
imports, or snapshots the host checkout. `--ref` cannot replace the configured
repository; `--local-only` creates an empty managed repository; reuse preserves
current work until an explicit owned destructive operation.

The module provides workspace plan, state, creation, receipt, export, and
recovery contracts under `spec/system/interfaces/workspace/`.
Copied inputs, generated inputs, read-only host views, and credentials belong
to `projections`, not to workspace acquisition.
