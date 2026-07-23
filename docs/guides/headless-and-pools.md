# Headless use and worker pools

Headless Codex supports prompt files and stdin, native ordered events, final
output, JSON/JSONL envelopes, synchronous and asynchronous runs, follow, wait,
timeout, cancellation, signals, backpressure, and exact termination meaning.

Independent top-level environments and revisions have collision-free identity,
workspace, state, networks, ports, engines, external-target boundaries, registries, and
credentials. Reusable workers use atomic leases, heartbeats, capacity and idle
limits, stale recovery, readiness, and reset-before-reuse.

Official Codex subagents and ordinary subordinate workloads remain inside their
configured environment boundary and receive equivalent policy where
enforceable. Any nested or delegated environment is a separate explicit
resource and authority decision, never an accidental consequence of tool
execution.
