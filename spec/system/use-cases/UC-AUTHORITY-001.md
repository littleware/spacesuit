---
id: UC-AUTHORITY-001
aliases: []
type: use-case
title: Change and verify environment authority
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
modules_involved: [backend-docker, configuration-policy, host-control, kubernetes-targets, network-control, projections, workspace]
supports: [HLR-PLATFORM-003, HLR-PLATFORM-004, HLR-PLATFORM-005]
---

# UC-AUTHORITY-001: Change and verify environment authority

## Journey overview

The owner changes a hierarchical capability subtree, previews the exact
authority and lifecycle impact, and applies it through a transactional restart
or recreation. The resulting report proves stale grants disappeared. No CLI,
environment variable, backend default, or generated manifest can broaden the
configured request.

## Sequence diagram
```mermaid
sequenceDiagram
  participant O as Owner
  participant H as host-control
  participant P as configuration-policy
  participant B as Selected backend
  O->>H: Preview changed spacesuit.yaml
  H->>P: Compile requested plan and compare fingerprints
  P-->>O: Effective diff, action, denials, residual risk
  O->>H: Explicitly authorize the planned lifecycle action
  H->>B: Recreate or restart exact owned boundary
  B-->>P: Realization receipts and exact inspection
  P-->>O: Requested, effective, realized, and verified report
```

## Steps

1. Parse and structurally validate the complete configuration, including
   dormant descendants. Do not resolve host values or secrets for a disabled
   subtree.
2. Compare requested and current immutable plans. Classify every change as hot,
   restart, recreate, rebuild, or immutable and list preserved or removed state.
3. Reject attempts to restore an ancestor-denied grant, target collisions,
   omitted host-engine choice, unsupported backend behavior, or effective
   dependencies on dormant nodes. Input order cannot settle a contradiction.
4. Display the requested/effective authority diff and exact destructive action.
   A command-line switch cannot alter the grant decision.
5. After explicit authorization where required, realize the complete boundary
   change without a partial policy transition.
6. Inspect resources and compare installed state to prove removed mounts, routes,
   sockets, credentials, identities, ports, and privileges are absent.

Misuse cases include a repository attempting to add a grant through an unknown
field, a backend fragment adding a socket, an environment variable enabling a
route, a disabled parent with an effective dependent, and an unsupported denial
that a provider could approximate only by broadening access. All are invalid.

## E2E scenario
```gherkin
Given an existing environment has an explicitly granted host resource
When the owner disables its capability parent in spacesuit.yaml and applies the previewed recreation
Then every descendant is effective-disabled
And no command-line environment or backend input restores the grant
And exact inspection proves the old authority is absent
And unrelated declared durable state is preserved exactly as previewed
```

## Metrics / SLIs

- Equivalent configuration and capability facts produce byte-equivalent
  redacted plans and fingerprints on every host.
- Every security-significant plan diff has a complete reason and evidence path.
- Negative tests find zero stale grants after an accepted boundary transition.
