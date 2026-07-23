# Release quality

Every Spacesuit release carries evidence for its public claims:

- exact native host, local runtime, Codex, image, target, CNI, and resolved-plan
  identities for every supported platform combination;
- requirement, security-control, interface, and automated-test traceability;
- denial probes, failure injection, recovery, concurrency, performance, and
  sustained-use results;
- packaging, clean installation, update, rollback, uninstall, and cleanup
  records; and
- documentation, accessibility, license, provenance, secret, archive, and
  image-layer audits.

Supply-chain evidence includes signed checksums, immutable image digests,
software bills of materials, build provenance, license notices, vulnerability
results, and secret scans. A required platform combination cannot be replaced
by emulation or a skipped test.

Public behavior is limited to what this evidence demonstrates. A capability
that cannot be enforced or verified on a supported combination is rejected
there rather than presented as a weaker approximation.
