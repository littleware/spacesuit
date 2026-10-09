# Spacesuit architecture views

These SVGs explain the current contract. The hosting design's
[section 1](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md#1-shared-implementation-and-backend-effects)
is the sole backend seam table; the diagrams confer no implementation or
qualification verdict.

| View | Contents |
|---|---|
| [Kubernetes overview](architecture.svg) | Client routes, Controller/Hub, environment and policy/engine placement |
| [Kubernetes objects](architecture-objects.svg) | Compute, authority, storage and network across three namespaces |
| [Docker deployment](architecture-docker.svg) | Local compute, authority, storage and network |
| [Shared components](architecture-reuse.svg) | Shared behavior and provider effects |

Native clients use transient authenticated API exec/forward. The optional Hub
opens Slack outward, calls the Controller through private automatic mutual TLS
and reaches the exact environment over restricted SSH. Official phone/Desktop
Remote uses the app-server's outbound relay connection. One setup command prepares
the cluster; project registration saves the configured runtime binding.

Each environment is one project-image container with closed supervision. Both
modes use a user namespace and the common automatically installed sandbox profile.
Default sudo cannot administer the governing network; strong has no root or
capabilities. Environment-owned storage preserves packages and filesystem changes
through replacement and stop. Explicit volume scopes remain separately retained.
Default Codex activation occurs inside the same running Pod at observed idle.

One network engine per eligible node installs and reads back the shared program.
The Controller compares the digest and opens one exact boot. Strong policy startup
begins at address assignment and overlaps primary startup/rule installation; its
own baseline must be ready before listeners open. No packet probe runs on launch.
The gateway preserves encryption and routes only to allowed servers/ports/protocols;
it does not decide which site on a shared server is used. Drift installs drop-all
that cuts open connections before normal stop. Both backends preserve admitted
work and authenticated same-boot remote control during observation loss, while
blocking new boots, credential delivery and authority changes (ADR-013).

The [RuntimeBackend port](../../../crates/spacesuit-core/src/runtime_control/contract.rs)
and neutral provider types keep lifecycle ownership in the shared runtime. T002
extracts the existing service/admin/preparation code, changes shared admission and
gateway behavior, measures Docker first and proves common conformance. The provider
adds physical effects without a separate setup state machine, journal or store.

Read the [hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md),
[network design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md),
[provider interface](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md),
[plan](plan.md), [acceptance](acceptance.md) and [automation](automation.md) for
the exact resource/lifecycle contract and entry decisions. The views use the
existing Periwinkle style, with no external assets. Only their SVG sources are
retained; render previews are disposable.
