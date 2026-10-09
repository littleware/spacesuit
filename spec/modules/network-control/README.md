# Network control module

This module owns the enforcement programs derived from normalized egress, DNS,
ingress, published-port, and host-route grants in the immutable resolved plan;
native-host policy gateway and resolver lifecycle plus provider-outer
equivalents; active network verification; health
behavior; and metadata-only access decisions. `configuration-policy` remains
the sole owner of requested and effective network intent.

Its records of truth are `NetworkPolicyPlan`, gateway and publication plans,
the active Codex endpoint routes derived from resolved configuration,
realization receipts, health state, and verification results. It never creates a route
absent from the resolved plan. Where a denial is claimed, the same effective
policy covers every applicable runtime, Codex app-server, hook,
service, build, private-engine workload, registry client, and owned
external-target probe. Initial credential delivery waits for installed-state comparison,
and an unenforceable request fails rather than broadening access. Destination
control is not process isolation or data-loss prevention.

For an effective plan with no enforcement-bypass grant, the module can issue a
bounded `verified` policy-containment result. For a local Docker provider, one
persistent primary environment container starts with only a trusted admission
supervisor. The native host controller starts the policy gateway and policy
resolver, creates a fresh single-use admission nonce, and uses a short-lived,
digest-pinned helper with only the required network-administration authority to
enter the primary network namespace and install the complete kernel program.
The helper exits and is removed before admission. No persistent control-plane
sidecar is permitted. The admitted workload has no `NET_ADMIN`, `NET_RAW`,
`BPF`, or `SYS_ADMIN` capability and no unmediated device.

The namespace-scoped kernel state is outside workload authority even though it
lives in the same network namespace. A full default-drop program covers every
inventoried attachment, both address families, every IP protocol, DNS,
ingress, egress, and alternate control channel. Hostname traffic can leave the
environment only through the native-host policy gateway and resolver. A
direct upstream path is valid only for an explicit IP or CIDR grant. Any
namespace replacement, restart, new attachment, changed route, stale nonce,
or unverifiable helper exit revokes admission and requires fresh installation
and verification before work resumes.

Provider-observed identity and anti-spoofing must be active, the data plane
must fail to denial or no connectivity, and current external evidence must
pass from every origin. Root inside a workload is treated as hostile. A raw
host-engine endpoint, privileged runtime, host namespace, enforcement-admin
capability, writable enforcement surface, unmediated device or control
channel, ungoverned attachment, or equivalent broad grant produces
`expanded-authority`, never `verified`. Missing or failed proof produces
`failed` or `unverifiable` and blocks an otherwise eligible plan. This result
is bounded by the recorded trusted controller, host, kernel or virtualization
layer, runtime, and network provider. It is not a claim against defects or
compromise inside that trusted computing base.

Spacesuit never terminates or intercepts provider TLS. TLS remains end-to-end
from the official client to the exact upstream DNS destination through any
declared enforcement gateway; the gateway neither injects a trust anchor nor
inspects plaintext. A backend that requires TLS interception to enforce the
selected policy is unsupported and fails closed before credentials or work.
For the effective default-deny isolated posture, required Codex model and
authentication egress is compiled from the active provider, endpoint, and
authentication configuration. There is no generic provider-endpoint or
general-egress escape hatch. The Codex app-server is never a container port
publication. The installation-scoped unprivileged Radio Hub reaches each
exact existing app-server only through that environment's private
authenticated generation-fenced session. The session endpoint exposes only
documented app-server frames and bounded attachment/result operations; it is
not a public listener, general forwarder, shell, or authority source. Hub
provider egress and each Hub-to-session route are inventoried control-plane
paths in the resolved policy. The Hub has no engine endpoint, Kubernetes
workload-management token, or project mount. A separately provisioned
optional Runtime Controller alone may hold bounded runtime authority and has
no provider credential. Official Codex Remote may still use its authenticated
host-loopback bridge, and Desktop its upstream SSH proxy path; neither path is
a container publication or general forwarding grant.

The module provides network plan, gateway, port-publication, receipt, health,
and verification contracts under
`spec/system/interfaces/network-control/`. Backends supply enforcement
primitives but neither this module nor a backend can add, remove, or reinterpret
an allowed destination or publication grant.
