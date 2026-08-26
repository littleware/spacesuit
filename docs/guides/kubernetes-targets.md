# Kubernetes development from Spacesuit

Spacesuit does not create, manage, or govern Kubernetes clusters or resources.
The agent uses ordinary development tools and instructions inside its project
environment, just as it would in any other development container.

Spacesuit provides one narrow convenience: it can copy a selected host
kubeconfig file or directory into the environment, select an existing context,
and rewrite loopback API-server addresses so a container can reach a cluster on
the host.

## Configuration

```yaml
kubeconfig:
  context: spacesuit-local
  seed:
    enabled: true
    mode: config
    # Defaults shown below; omit them for the common case.
    source:
      base: host-home
      path: .kube/config
    target:
      base: environment-home
      path: .kube/config
  rewriteLoopback:
    enabled: true
    host: host.docker.internal
    tlsServerName: 127.0.0.1
```

`mode: config` copies one file. `mode: dir` copies the configured directory,
including certificate or key files referenced by the kubeconfig. Explicit
source and target paths use the same bounded path rules as other copied
inputs.

When `context` is set, that context must already exist in the copied file and
becomes `current-context`. Loopback rewriting changes only API-server hosts
equal to `127.0.0.1`, `0.0.0.0`, `localhost`, or `[::1]`; remote endpoints are
left unchanged. `tlsServerName` is optional and is added only to rewritten
cluster entries.

The resulting files are copied through the normal projection path with mode
`0600`. Their contents are not written to plans, receipts, or logs.

## Agent responsibility

The project image may include `kubectl`, `k3d`, Helm, or other tools, or the
agent may download them when project instructions allow it. Spacesuit has no
Kubernetes-specific CLI operations, controller, target registry, RBAC model,
namespace lifecycle, or cleanup engine.

For a host-local k3d workflow, the environment also needs access to the
selected Docker engine and network egress to download any tools or images. The
agent then creates, operates, and deletes the cluster using normal commands.

## Qualification journey

WP-012 uses one disposable cluster in two phases:

1. An agent in an ordinary Spacesuit environment obtains its tools, creates a
   k3d cluster through Docker Desktop, and performs a basic workload operation.
2. The kubeconfig is exported, a fresh Spacesuit environment receives it
   through the production seed/rewrite path, reconnects and performs CRUD, and
   the agent deletes the cluster.

This proves both agent-created local-cluster development and fresh-environment
reconnection without introducing Kubernetes product machinery.
