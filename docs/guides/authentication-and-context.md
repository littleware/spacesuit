# Authentication and context

Only explicitly configured context reaches an environment: selected Git and SSH
material, cloud/Kubernetes identity, instructions, skills, MCP configuration,
certificates, files, and environment values. Whole-home copy and whole-host
environment inheritance are absent.

The official host Codex authentication file is an opaque one-way source. A
readable non-empty stable snapshot is placed in restrictive owned secret
storage; its bytes never enter the resolved plan. Missing, empty, unreadable,
partial, concurrent, or unstable input produces a metadata-only warning and
preserves a prior complete snapshot or injects none. It never publishes a
source version, partial snapshot, or empty replacement for unavailable input.
Integrity, ownership, permission, publication, or exposure failure blocks.
Environment changes never flow back to the host, and Spacesuit does not
implement upstream token refresh.

Selected kubeconfig contexts preserve server identity and safely relocate
referenced files or endpoints. Unrelated ambient contexts are excluded.
