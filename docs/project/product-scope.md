# Product scope

Spacesuit is the local-first control plane for a fully equipped Codex
development environment. It combines five product responsibilities:

1. Resolve one exact compatible native Codex client and environment harness.
2. Build or select the Linux development environment and its managed workspace.
3. Compile one hierarchical authority declaration into a typed, redacted plan.
4. Realize and verify runtime, host, network, engine, credential, and external-
   target access without inventing grants.
5. Preserve user work and operate owned resources safely through concurrent
   use, faults, updates, recovery, and cleanup.

The official Codex CLI remains the user interface. Spacesuit does not implement
the model API or replace Codex interaction semantics. External runtimes,
registries, source hosts, cloud services, and development targets remain
separately installed and governed systems.

Supported behavior is published as an exact compatibility contract rather than
an inferred promise. A host, runtime, target, or version outside that contract
fails preflight with a specific explanation.

See [how it works](../concepts/how-it-works.md), the
[configuration reference](../reference/configuration.md), and
[release quality](release-quality.md).
