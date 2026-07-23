# Troubleshooting

Spacesuit diagnostics group failures into typed families and include safe next
actions:

- invalid or unsupported configuration and capability plans;
- missing, stale, or incompatible Codex pairs;
- unreadable host authentication or projection sources;
- runtime, path-sharing, storage, port, engine, or registry readiness;
- external-target identity, RBAC, CNI, route, or credential failures;
- enforcement-health loss and governed-workload quiescence; and
- journal, lock, lease, migration, ownership, or durable-state recovery.

Start with `doctor` for host and dependency facts, `status` for environment
health, and `inspect` for the redacted plan, authority, owned resources, and
enforcement evidence. Diagnostics never recommend broadening authority as a
generic fix. An unsupported request is corrected in configuration or remains
rejected.

See [doctor and diagnostics](doctor-and-diagnostics.md) and
[recovery](recovery.md).
