# Spacesuit project instructions

Spacesuit is a local-first development environment for coding agents. Codex is
the first supported agent. Keep the product boundary small: the native host
controller owns policy and lifecycle, while the selected agent runtime and
every model-generated tool run inside the managed environment.

Implement the accepted work packages in dependency order. Prefer direct,
idiomatic Rust and the smallest design that is correct, reliable, secure, and
performant. Do not add speculative services, stores, compatibility layers,
test products, or generated evidence systems.

Before changing behavior, read the relevant canonical files under `spec/` and
the repository guidance in `AGENTS.md`. Run focused tests while developing and
the work package's complete acceptance commands before completion.
