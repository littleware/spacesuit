# Custom environments

Projects select a verified Linux amd64/arm64 base or build a
custom image with explicit context, Dockerfile, target, platform, cache, secret,
and SSH inputs. Codex receives the complete compilers, debuggers, profilers,
browsers, infrastructure tools, services, and administrative ability needed
inside the configured boundary; project tooling does not fall back to the host.

Hooks have ordered stages, working directories, environments, timeouts, retry
and failure rules. Services and caches have explicit health, dependency,
resource, ownership, policy, and retention behavior. Build secrets must be
absent from arguments, contexts, caches, layers, history, logs, and provenance.

Runtime caches, build-cache imports, and service networks are private unless
their environment record references an active named leaf under
`capabilities.sharing`. Environment records cannot create sharing authority,
carry raw share IDs, or restore a grant suppressed by a disabled ancestor.
