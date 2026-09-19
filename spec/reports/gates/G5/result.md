# G5 verdict: capability and network enforcement

Verdict: accepted for the bounded first-cut implementation gate

Corrected G4 is accepted. WP-009 passes its deterministic grant, authority,
transition, and fail-closed checks. WP-010 now passes both the ordinary product
path and the invocation-bound strong-network product path on the native Windows
10 Docker Desktop reference cell.

The strong path is exercised through the actual `spacesuit exec` lifecycle. It
derives exact active Codex model/authentication routes from the resolved
configuration, installs and inspects default-deny namespace policy, keeps one
primary container and no persistent policy sidecar, removes the short-lived
helper before admission, re-gates after restart, and stops the environment
when policy-service health is lost. Ordinary mode remains the default, carries
no containment claim, and preserves explicitly configured raw host-engine
access.

G5 therefore unlocks WP-011, WP-012, and WP-020. This verdict does not certify
release containment or claim the deferred persistent strong-mode
`start`/Dev Container, Radio, or remote-acquisition paths. G9 still requires
the complete hostile-runtime, component-fault, macOS Docker Desktop, OrbStack,
and network-transition matrices; missing cells remain unverified.

Inputs:

- `spec/reports/work-packages/WP-009/result.md`
- `spec/reports/work-packages/WP-010/result.md`
