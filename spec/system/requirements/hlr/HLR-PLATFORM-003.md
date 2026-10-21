---
id: HLR-PLATFORM-003
aliases: []
type: hlr
title: Make every environment authority explicit enforceable and inspectable
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-07-20'
updated: '2026-10-20'
---

# HLR-PLATFORM-003: Make every environment authority explicit enforceable and inspectable

## Outcome

The developer can see, choose, and verify the requested, effective, realized,
and verified authority of an environment together with recorded residual risk.
A strict hierarchical configuration is the only source of grants; every
backend either enforces the same typed request or rejects it before
credential-bearing work begins.

For an eligible restricted plan, the owner receives a positive, bounded
policy-containment guarantee: Codex and every process it causes to run cannot
cross a network or control boundary outside the exact resolved plan or modify
the enforcement that supplies that guarantee. The native Rust controller
places that enforcement outside workload authority, in the host or backend-VM
kernel, runtime, selected provider plane, or a namespace-scoped kernel program
installed before admission. It is never a workload-controlled process and
never a persistent controller or firewall sidecar container. A pinned setup
helper may install and verify the kernel program, but it exits and drops every
handle before Codex starts.

## Scope

- In scope: filesystem, workspace, credential, secret, engine, Kubernetes,
  network, DNS, port, service, privilege, device, resource, and persistence
  capabilities.
- In scope: highly integrated environments and tightly constrained
  environments expressed directly by the same capability tree. V1 has no
  capability presets or named security modes.
- In scope: requested, effective, realized, verified, and residual-risk
  reporting with stable negative tests.
- In scope: one native host control plane, one persistent primary environment
  container in the ordinary realization, zero persistent policy-control
  sidecars, a departed provider setup helper where required, and governed
  enrollment before any requested subordinate workload starts.
- Out of scope: perfect containment, data-loss prevention, protection of
  deliberately granted resources, or protection from a trusted host or
  external-target administrator.

## Success metrics

- Omitted capability subtrees resolve disabled, except that host container-
  engine access requires an explicit deny, mediated, or raw choice at
  `capabilities.engines.host.access`. The optional environment-private engine
  subtree resolves to denied with `not-applicable` durability when omitted.
- The v1 tree accepts only named capability families and rejects unknown
  children and recursive managed-environment fields.
- Disabling a parent produces no effective descendant grants on any backend.
- Every claimed denial has a negative test in every applicable release cell.
- No unsupported request is ignored, approximated, or silently broadened.
- Workload root cannot alter the outer firewall, resolver, gateway, origin
  identity, raw-engine denial, or admission decision. If a selected backend
  cannot prove that property without a policy-control sidecar, the restricted
  plan is rejected for that cell.
- Raw host-engine access is supported only as an explicit expanded-authority
  grant. It is never reported as policy-contained. A mediated host-engine
  grant is eligible only through a closed Spacesuit-owned host interface that
  keeps every raw engine endpoint unreachable and enrolls each child before
  start.

## Stakeholders

- Developers choosing the useful boundary for each project.
- Security reviewers evaluating enforcement and residual risk.
- Backend implementers compiling the shared resolved plan.

## High-level acceptance criteria

```gherkin
Given an owner-authored capability tree disables a host-access parent
And descendants remain configured below that parent
When Spacesuit compiles and realizes the plan
Then every descendant is reported as suppressed and grants no authority
And a dependent effective capability makes the configuration invalid
And backend probes prove the denied resources remain unreachable
```

## Notes / assumptions

- Codex and every process it causes to execute may behave maliciously outside
  the owner-authored authority declaration. Repository files and tool output
  are workload inputs and cannot introduce grants.
- Command-line options and environment variables cannot create, enable,
  broaden, or mutate capability grants.
