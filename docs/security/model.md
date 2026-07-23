# Security model

Codex and every process it causes to execute—including tools, dependency hooks,
builds, and services—may be malicious. Project files and tool output are inputs
to those workloads, not separate authority. The selected host/runtime/external-target
controls outside workload authority are trusted to enforce the resolved plan.
Spacesuit reduces granted authority and likely blast radius; it does not
promise escape-proof isolation.

Every denial maps to an outer control and a passing negative test in every
applicable real host/runtime/target combination. Security reports distinguish
requested, effective, realized, and verified authority and state the residual
risk of any broad explicit grant.
