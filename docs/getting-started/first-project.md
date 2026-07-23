# First project journey

This walkthrough explains the decisions involved in opening a project. Exact
installation commands and artifact names are release-specific, but the
configuration and safety model remain the same.

## 1. Choose the workspace source

A remote workspace names one HTTPS or SSH Git remote and optionally one branch,
tag, commit, or detached ref. If the ref is omitted, Spacesuit resolves and
records the remote's advertised default before creating the workspace.

A local-only workspace starts as an empty managed repository on `main`, has no
remote, and rejects push until one is added explicitly inside Git.

Neither mode imports the current host checkout.

## 2. Define the environment

Select a verified immutable image or a reproducible build. Then declare the
runtime user, init process, resources, tool checks, setup hooks, caches,
services, health checks, and named persistent state.

The smallest useful configuration still makes host-engine authority explicit:

```yaml
schemaVersion: "1"
project:
  id: example
backend:
  kind: docker
  target:
    product: docker-desktop
    context: desktop-linux
codex:
  version: latest
workspace:
  mode: local-only
capabilities:
  enabled: true
  engines:
    enabled: false
    host:
      access: deny
```

This is an excerpt, not a complete schema example. See the
[configuration reference](../reference/configuration.md) for the full
environment, lifecycle, and concurrency roots.

## 3. Add only required connections

Declare each input or external capability by purpose:

- copy a host file when the environment should own an isolated snapshot;
- use a live read-only view only when current host changes are required;
- project a narrowed Git, SSH, cloud, or Kubernetes context instead of copying
  a whole home directory;
- deliver secrets through an opaque file, environment, forwarding, or
  provider-store channel;
- list exact DNS, egress, ingress, port, engine, device, privilege, and target
  identity grants; and
- name any cache or service-network sharing explicitly.

Credentials do not imply network routes, and network routes do not imply
credentials. A service definition cannot create a sharing or identity grant.

## 4. Review the resolved plan

Run `spacesuit plan` from the directory containing `spacesuit.yaml`. The
command is read-only: it validates the configuration, discovers runtime facts,
and prints the redacted plan and authority diff without resolving secret bytes
or creating provider resources.

Before creation, review:

- source configuration digest and selected project/environment identity;
- effective capabilities and any descendants suppressed by a disabled parent;
- exact paths, ports, sockets, routes, runtime context, and external target;
- host-engine and private-engine decisions;
- state durability and destructive scopes;
- runtime support or rejection for each requested behavior; and
- residual authority created by broad explicit grants.

The plan is redacted. It identifies secret and host-private inputs by safe
labels or digests, not by content.

## 5. Preflight and create

Preflight discovers the selected runtime and target read-only, verifies the
Codex release pair, checks storage and path behavior, validates every provider
capability, and reserves collision-prone resources. Unsupported or ambiguous
behavior stops here.

Creation then allocates owned resources, initializes `/workspace`, runs setup
hooks, starts required services, applies network controls, inspects realized
state, and runs denial probes. Credentials and Codex start only after the
environment is ready and policy verification succeeds.

Run `spacesuit doctor` first when a host or runtime prerequisite is uncertain.
Then open the environment:

```text
spacesuit open -- [ordinary Codex arguments]
```

Everything after `--` belongs to the official Codex client. It cannot add a
Spacesuit capability.

## 6. Work and operate

The official Codex client attaches natively. Tool processes run inside the
environment and see only the configured resources. You can detach without
stopping, resume the same session, open another revision independently, or run
headlessly using the same plan.

Operational commands expose status, resource ownership, service health,
authority, network evidence, locks, leases, and state. Reset and remove always
preview their scopes. Recovery never assumes a user hook or external write is
safe to repeat.

Useful first commands are `spacesuit status`, `spacesuit inspect`,
`spacesuit exec -- PROGRAM [ARG...]`, and `spacesuit stop`. Stopping compute
preserves durable workspace and session state.

Next: [workspaces](../guides/workspaces.md),
[custom environments](../guides/custom-environment.md), and
[host integration](../guides/host-integration.md). The complete surface is in
the [command-line reference](../reference/cli.md).
