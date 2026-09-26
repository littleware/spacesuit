# Activated runtime launch contracts

The owner accepted the WP-024 design in PR #165 on 2026-09-26. Its draft delta
has been consolidated into the existing canonical interfaces; the duplicate
draft schema is removed.

- IFC-HOST-CONTROL-RUNTIME-002 v5 and its `runtime-controller.schema.json`:
  closed public lifecycle/capability/status and separate private publication.
- IFC-CONFIGURATION-POLICY-PLAN-001 v6 and `schemas/spacesuit.project.schema.json`:
  default-on registration refresh and selected Codex auth live/copy mode.
- IFC-PROJECTIONS-MATERIALIZATION-001 v3: exact runtime input references,
  private RO/RW bindings and mode-specific authentication delivery.
- IFC-HOST-CONTROL-OPERATIONS-001 v5: project register/status/unregister.
- IFC-BACKEND-DOCKER-PROVIDER-001 v4: prepared-input shared lifecycle effects.

The plan owns coordinated migration and rollback. No product behavior is
claimed until T002-T008 implement and verify these accepted contracts.
