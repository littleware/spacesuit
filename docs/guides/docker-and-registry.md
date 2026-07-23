# Docker and registries

Host-engine and environment-private-engine authority are independent allow/deny
decisions. It is valid to grant neither, either, or both when the selected
backend can enforce and verify the plan.
An allowed host engine carries one closed endpoint identity—kind plus exact
target digest—from the resolved plan through provider request and inspection.
A denied host engine carries no endpoint identity. Dropping or changing an
allowed identity is a contract failure.

Environment-owned Docker engines and registries receive unique identities,
networks, storage, ports, addressing, trust, and cleanup receipts. Two
same-project revisions may use identical internal names and tags while
retaining different images and data without crossing.

Docker provider receipts use the canonical durability taxonomy for compute,
workspace, Codex session, credentials, caches, copied input, runtime overlay,
service state, engine, and registry. The controller journal remains
host-owned and never becomes a Docker resource or destructive scope. Cleanup
removes only exact nonce-bound owned resources in separately authorized scopes.
