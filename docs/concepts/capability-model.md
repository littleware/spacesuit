# Capability model

`spacesuit.yaml` is the only source that can grant authority. Security-relevant
options form one hierarchy rather than unrelated switches or named modes. A
disabled parent makes its complete subtree effective-disabled. Descendant
settings remain structurally validated and visible but inert; they do not cause
host reads, secret resolution, or backend discovery.

Host-engine access is the one required explicit decision:
`capabilities.engines.host.access` must be `allow` or `deny`; omission is
invalid. The independent `capabilities.engines.private` subtree is optional.
Omitting it resolves private-engine access to `deny` with `not-applicable`
durability. Other omitted capability subtrees resolve disabled.

The tree admits only named host-input, credential, network, engine, privilege,
device, Kubernetes-identity, and sharing families. Sharing has separate named
leaf-grant collections for runtime caches, build-cache imports, and service
networks. Environment records can reference an active leaf but cannot create
authority, carry raw sharing identities, or restore a descendant suppressed by
a disabled ancestor; build-cache exports remain private. Publications are
nested under network ingress; registry durability stays under engines;
lifecycle and reusable-pool reset scopes are separate closed configuration
roots. Unknown fields, free-form child maps, and recursive managed-environment
fields are invalid. Command-line options and environment variables may select
configured operations, but cannot broaden grants.

Reports distinguish configured, requested, effective, realized, verified, and
residual authority. Resolved authority uses one closed canonical capability-
path vocabulary, ordered immediate-parent links, and typed component-plan
digests, so redaction does not collapse leaf intent to booleans. Persisted
plans, diffs, and policy reports expose only redacted provenance, coded public
reasons, and digest identities where a value may reveal a host path, user
content, or private identifier. A backend that cannot implement or verify the
exact request rejects it before project execution or credentials.
