# First project journey

The first-project flow keeps configuration and authority review ahead of
execution:

1. Add a versioned `spacesuit.yaml` to the project.
2. Select a configured remote repository and ref, or an empty local-only
   workspace.
3. Choose the environment image or build and declare tools, hooks, services,
   caches, resources, and durable state.
4. Grant only the host inputs, credentials, network routes, ports, engines,
   devices, privileges, sharing, and external identities the project needs.
5. Explicitly allow or deny host container-engine access.
6. Review the redacted resolved plan and effective-authority report.
7. Let preflight inspect the host and runtime, create owned resources, and run
   required denial probes.
8. Open the official native Codex client against the matching environment
   harness.

From there, inspection and lifecycle commands detach, resume, checkpoint,
export, recover, reset, or remove exact owned scopes. See the
[configuration reference](../reference/configuration.md),
[workspace guide](../guides/workspaces.md), and
[capability model](../concepts/capability-model.md).
