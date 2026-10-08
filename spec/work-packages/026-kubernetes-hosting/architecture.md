# Spacesuit architecture diagrams

These explanatory views show the current draft contract. They do not authorize
implementation or establish runtime qualification. The canonical designs and
interfaces contain the complete requirements.

| Diagram | Contents |
|---|---|
| [Kubernetes overview](architecture.svg) | Native, Slack and official Remote paths; shared Controller/Hub; environment; namespace engine; default and strong modes |
| [Kubernetes objects](architecture-objects.svg) | Compute, authority, storage and network across the three namespaces |
| [Docker deployment](architecture-docker.svg) | Existing local deployment in comparable compute, authority, storage and network columns |
| [Shared components](architecture-reuse.svg) | Each shared behavior beside the physical effects supplied by the two providers |

The SVGs use the existing Periwinkle design system: a 1280-unit light field,
system fonts, rounded panels, labeled directed connections and no external
resources. Yellow lines show connections opened outward; dashed provider panels
identify infrastructure supplied outside Spacesuit. Diagrams show required
architecture, not a measured reuse percentage or unchanged-binary claim.

## Placement and communication

Native owners use authenticated Kubernetes API exec/forwarding. The optional
Radio Hub opens its Slack connection outward, calls the shared Controller over
private mutual TLS and reaches the exact environment over restricted SSH. Phone
and Desktop Remote use OpenAI's relay, reached by the official app-server's
outbound connection. Those clients do not route through the Slack adapter.

The system namespace enforces Restricted and contains one Controller plus a Hub
only when Radio is enabled, each with independent retained state. The Controller
alone receives its scoped hosting API token. Exact-name GET binds all three
namespace UIDs; workload effects and fixed engine exec are separate grants.
Create-Pod authority makes the workload namespace an exclusive Controller trust
domain. Neither Hub nor environment receives hosting API credentials.

Each environment is one Pod per logical environment/session. A protected non-root
supervisor starts closed, then supervises sshd and one official app-server after
current admission. Workspace and complete Codex home use separate retained claims.
The same shared lifecycle owns registration, journal, quota, uncertainty, updates
and removal; the provider cannot become another lifecycle coordinator.

Default mode uses a Pod user namespace. The agent may sudo to root inside it;
that root maps to an unprivileged node UID. The required Docker endpoint is an
environment-private rootless engine in the same Pod/user namespace, with shared
workspace and user-mode nested networking. Strong mode has no root, capabilities,
privilege escalation or engine. Spacesuit machinery stays non-root in both modes.

## One network program per environment

An administrator installs the namespace-engine DaemonSet in the third namespace
on every eligible workload node. Its fixed non-root executable holds NET_ADMIN
and SYS_ADMIN and mounts the runtime network-namespace directory read-only. It
has no host PID/network namespace, runtime socket, API token or project data.
That authority is still part of the trusted computing base.

The engine enters the bound Pod namespace, installs the shared compiler's
baseline or restricted program, reads it back and reports typed observations.
The Controller also requires allowed and denied probes in the closed primary.
The workload cannot administer its governing namespace. Neither mode depends on
CNI NetworkPolicy enforcement; qualification runs with it disabled.

Default mode permits ordinary egress while denying protected installation,
peer, node, hosting API/runtime and metadata paths. Strong hostname routes use
the shared resolver and pass-through gateway in one separate non-root policy Pod
behind an ordinary Service. Explicit address grants keep their direct path.
Upstream TLS stays end-to-end. There is no second namespace program or Pod guard.

Controller/API/engine loss preserves already-installed kernel state and admitted
work, while new admission and fresh proof are unavailable. Observed drift causes
drop-all then stop/fencing. A new workload boot starts closed and cannot inherit
an old receipt. Docker retains its existing joined installer, host policy services
and stdin lease. These are provider-specific physical mechanisms under shared
policy meaning; different listeners yield different bytes/digests.

## Shared code and required adaptation

| Boundary | Shared responsibility | Kubernetes effect |
|---|---|---|
| Runtime Controller | Registration, prepared launch/Fresh, journal, quota, setup and update decisions | Exact Kubernetes handles, API effects and current physical observations |
| Radio and environment session | Authorization, delivery, task identity and session wire v3 | Private mTLS connector, API forwarding and runtime-user file snapshots |
| Configuration | Public schema, independent grants and validation | Explicit private owner profile and versioned internal plan binding |
| Workspace and projections | Acquisition, source mode/target/access, credential gates and refresh | Retained claims and exact cluster source UID/subpath; non-root file helper |
| Codex updates | Verification, staging, observed-idle activation and notices | Verified read-only runtime volume and deliberate Pod replacement |
| Network control | Compiler, normalized inspector, resolver/gateway, policy and admission | Namespace access, engine protocol and typed listener/peer bindings |

The [RuntimeBackend port](../../../crates/spacesuit-core/src/runtime_control/contract.rs)
is the lifecycle seam. The current
[Docker Controller service](../../../crates/spacesuit-provider-docker/src/bin/runtime_controller/server.rs)
and its administration/preparation types require extraction, not duplication.
The [provider envelope](../../../crates/spacesuit-core/src/backend/provider.rs)
alone does not prove shared lifecycle. The
[Hub client](../../../crates/spacesuit-radio/src/runtime_controller_client.rs)
needs its private transport adaptation; the
[session protocol](../../../crates/spacesuit-agent-session/src/protocol.rs)
retains the current wire. T002 makes the shared extraction independently mergeable
and proves it through Docker regression plus common conformance.

## Qualification limits and sources

The complete unedited-init workflow is mandatory. The private-engine runtime/device
mechanism, default and strong Codex sandbox profiles, a bounded RWOP/idmapped CSI
fixture, complete shared live-auth semantics and automatic real-client coverage
remain subject to the explicit entry and acceptance evidence. Mechanism probes
cannot establish an implemented release or G12 acceptance.

| Source | Purpose |
|---|---|
| [Hosting design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md) | Resources, security, startup, storage and operations |
| [Network design](../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-002-STRONG-NETWORK.md) | One-engine mechanism, packet paths, admission and loss |
| [Provider interface](../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md) | Shared operation mapping, closed effects and observations |
| [Docker realization](../../modules/backend-docker/specs/SPEC-BACKEND-DOCKER-001-PROVIDER.md) | Existing local comparison |
| [Storage decision](../../system/architecture/adr/ADR-024.md) | Logical environment lifetime and retention |
| [Acceptance](acceptance.md) and [automation](automation.md) | Required K01-K35 local automatic procedures |
| [Specification report](../../reports/work-packages/WP-026/specification.md) and [feasibility](../../reports/work-packages/WP-026/feasibility.md) | Actual checks, blockers and unproven claims |

Only the SVG sources are retained. Render helpers and PNG previews are disposable.
