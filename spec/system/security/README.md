# System security specification

Status: G0-approved security design baseline; controls are not yet implemented
or release-verified.

This directory defines the system threat model, trust boundaries, security
controls, and negative test intent for Spacesuit. It interprets the active
architecture decisions and draft requirements without claiming that a control
is implemented or verified before its required evidence passes.

## Entry points

- [System threat model](threat-models/TM-PLATFORM-001.md)
- [Trust boundaries and data flows](trust-boundaries.md)
- [Security control registry](controls/README.md)
- [Negative security test intent](../../modules/platform/testcases/security/)

## Claim rule

A denial is not described as enforced until its trusted outer control is
identified, its applicable platform/backend cells are named, realized state is
inspected, and the corresponding negative test passes from every governed
workload origin. Explicit broad grants remain supported but reduce assurance
for the granted resource and are reported as authority, not containment.

Individual security artifacts remain draft until their requirement,
interface, work-package, and automated-evidence traces are complete and
owner-reviewed. G0 approval fixes the design and acceptance intent; it does
not claim runtime enforcement.
