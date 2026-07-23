# Network control

Configuration declares exact egress, DNS, routes, authenticated Codex loopback
transport, and published ports. Provider enforcement must cover every
applicable origin: runtime, hooks, builds, services, private-engine workloads,
registry clients, and owned external-target probe workloads.

Before credentials, Spacesuit inspects outer controls and probes declared paths
plus direct IP, alternate DNS/proxy, redirects, IP families, UDP, host gateway,
LAN/private, link-local, metadata, and undeclared ingress/egress. Unsupported
rules fail rather than widen access.

Enforcement-health loss closes start, attachment, and credential gates,
disconnects Codex, and records every origin as independently proven paused or
stopped, or explicitly unverified with no proof claim. Any running or
unverified origin is critical-uncontained. Durable state remains intact.
Recovery keeps gates closed and origins contained while one unchanged-plan
aggregate binds stabilized health, realized-state inspection, and the full
required negative probe suite. Healthy admission opens only after every check
passes with current denial proof.
