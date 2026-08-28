# Security limitations

Spacesuit reduces granted authority and likely blast radius. It does not claim
that a local development container or any supported runtime is an
impenetrable security boundary.

## Trusted-layer compromise

Spacesuit cannot protect against a defect, misconfiguration, or compromise in
the native host, kernel, hypervisor, selected container runtime, filesystem and
path enforcement, credential store, network enforcement, or controller binary.
For external targets, the same limitation applies to the API server, admission,
RBAC, identity, CNI, nodes, and storage trusted to enforce the plan.

A host or target administrator can generally observe or change resources under
their control.

## Deliberately granted authority

The workload can use what the owner grants. This includes reading a projected
file, sending a granted credential to its intended service, modifying an
allowed external target, using an exposed device, publishing a port, or
controlling an allowed engine.

Important broad grants include:

- a host container-engine endpoint;
- a privileged private engine or runtime;
- a general-purpose forwarded SSH agent;
- unrestricted or wide network routes;
- LAN or public ingress;
- sensitive host devices; and
- cluster-admin or broad cloud identities.

A host engine may create containers with host mounts, alternate networks, or
privileges beyond the primary environment. Spacesuit reports this residual
authority. Raw host-engine access voids a verified policy-containment verdict;
narrower inner controls do not contain it.

The generated initialization configuration explicitly selects raw access to
the selected host engine for convenience. This default therefore carries the
limitation above. Projects that require the strict boundary must explicitly
deny host-engine access and pass the complete current denial probes before
work starts.

A mediated engine path may retain narrower containment only after its trusted
native host implementation exposes only closed typed operations, constrains
every relevant engine operation, admits each created workload under the same
policy before start, and passes current inspection and negative probes. Calling
an endpoint mediated or proxied is not itself a security property.
The current provider does not implement this path and rejects mediated intent
before mutation or credential release.

The one-container restricted design depends on a required backend proving that
a short-lived setup helper can install and inspect namespace-scoped kernel
policy before admission and leave no workload-reachable administration path.
It also depends on native host policy DNS and gateway components remaining
healthy. If a required provider cell cannot prove those facts, that cell fails;
Spacesuit does not retain the containment claim by adding a persistent policy
sidecar or approximating the control.

## Allowed data flow

Spacesuit cannot determine whether project data sent to an allowed destination
is appropriate. Codex or another granted process may exfiltrate data through a
permitted source host, package registry, model service, external target, DNS
channel covered by the allowance, or any other reachable service.

Destination narrowing reduces opportunities; it does not provide semantic
data-loss prevention.

Radio intentionally sends selected prompts, attachments, progress, and results
through Slack. Slack can process and retain that plaintext content and its
metadata, and workspace administrators or a compromised paired account remain
provider-side risks. V1 does not add end-to-end encryption. Radio also cannot
make a sleeping or offline host execute or guarantee that Slack displayed a
notification.

A compromised paired Slack account can submit a valid supported inner approval
and cause work within the already frozen outer plan. Signed controller-authored
actions prevent model markup or ordinary text from becoming an approval, but
they do not make the paired owner account trustworthy after compromise. Slack
can never use that path to expand Spacesuit configuration, capabilities,
lifecycle, host authority, or destructive authorization.

Slack is a provider projection, not canonical Spacesuit storage. Workspace
retention, message edits or deletions, exports, search, and provider outages can
change or remove that projection. They do not rewrite the canonical app-server
thread or the host Radio journal, and Slack history is not a backup or recovery
authority for either one.

## External side effects

Recovery cannot make an arbitrary external operation idempotent. A timed-out
publish, cloud mutation, Git push, or database migration may have succeeded.
Spacesuit preserves evidence and requires an explicit retry or compensation
contract, but the external system remains authoritative.

Revoking a projected credential does not revoke tokens already issued or
actions already accepted. Use the external service's revocation and audit
facilities as well.

## Physical and availability failures

Spacesuit cannot protect against physical device loss, host filesystem
corruption, exhausted hardware, destructive administrator action, or loss of
all copies of durable data. Reviewed Git publication and exports reduce recovery risk but
are not a backup service unless the user stores and tests them appropriately.

Default-deny networking, credential gating, and containment may intentionally
stop work when enforcement is unhealthy. Availability is subordinate to an
honest denial claim.

## Unsupported environments

A platform, runtime version, architecture, target, CNI, path mechanism, or
capability outside the published compatibility manifest is not covered.
Spacesuit rejects an exact request it cannot enforce and verify rather than
silently approximating it.

## Shared hosts

Spacesuit is designed for an owner-controlled local machine. It does not claim
to establish a hostile multi-user host boundary between administrators or
other principals who can access the same runtime, state directories, sockets,
or process memory.

See [security model](model.md), [authority guarantees](authority-guarantees.md),
[platform matrix](../reference/platform-matrix.md),
and [reporting](reporting.md).
