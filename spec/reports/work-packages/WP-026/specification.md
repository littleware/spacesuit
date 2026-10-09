# WP-026 current specification state

Previous fully validated candidate: `8d1a6aa1710549dbe8d63a01f9eec1bc94558f7a3`.
The inspected-mode evidence amendment has focused acceptance, relative-link and
whitespace checks. Its final whole-branch trusted run follows the frozen evidence
commit; the exact head and outcome are recorded with
[PR 176](https://github.com/littleware/spacesuit/pull/176).
This is a specification and bounded feasibility change. No production
Rust, image implementation, dependency or hosted CI change is included. T001 is
incomplete and G12 is unaccepted.

## Current contract

The [package](../../../work-packages/026-kubernetes-hosting/spec.md) requires the
complete unedited-init workflow and both network modes. One non-root external
namespace engine installs the shared program for every environment, independently
of CNI enforcement. Default mode uses sandbox sudo and a private rootless Docker
endpoint; strong mode stays non-root with no capability, escalation or engine.
Shared lifecycle, configuration, projection, network and session interfaces now
state their physical effects and observations explicitly. Delivery begins with
an independently mergeable shared-runtime extraction and Docker regression.

The acceptance catalog contains 35 automatic local cases. K04 requires real code
and tests, sudo package installation, Docker build/run/Compose/localhost and
network isolation together. K35 covers both modes' drift, component loss,
rebinding and exact cleanup. Required real clients and useful-work proof remain.
The first cell is Kubernetes 1.36 / Linux amd64 / Windows native; additional
advertised cells require complete qualification.

## Checks actually run

| Command/check | Current result |
|---|---|
| `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check` | PASS: 8 valid examples, 11 rejected examples, 15 identity cases, 25 network and 20 readiness/authority rejection cases, 35 required scenarios; zero live cases |
| `python -I -B bin/spec-tools validate <target>` for schema, traces, modules, semantics, coverage, tasks, work-packages and work-package-readiness | PASS on the current amendment |
| `python -I -B bin/spec-tools traces generate` | PASS; derived outputs remain untracked |
| Changed-file relative links and `git diff --check` | PASS |
| PowerShell runbook parsing | PASS: all six command blocks |
| Shared provider conformance in `acceptance.py check` | PASS: 10 equal definitions, independently recomputed fingerprints, Radio accepted by three readers, six unknown-component/fingerprint rejections |
| Browser render of the three revised SVGs | PASS: no text outside canvas; native-size visual inspection, with corrected Remote origin and readable object/shared-component grids |
| `python -I -B bin/spec-tools validate interfaces` | PASS after the revision commit and again at the candidate above |
| Exact-base trusted bootstrap | PASS at the previous validated candidate above: approved root verified, validator exit 0 after 356433 ms |
| Tooling unit tests in the full trusted run | PASS; the two explicit Kubernetes ownership rules resolve the previous CODEOWNERS failure |
| `python -I -B bin/spec-tools validate codeowners --profile agent` | PASS after the approved two-line addition |
| Focused `--profile agent` arbitrations, clarifications, code-linkage and sensitive-changes | PASS |
| Pinned `--profile agent` work-package-front-door and workflow-policy | PASS; the final added/modified artifact mapping is explicit |
| `python -I -B bin/spec-tools validate drift --profile agent` | Exit 0 with a Windows decoding warning reading `origin/main`'s NFR-PLATFORM-OPS-004; not a clean scan of that file |
| Approved CODEOWNERS integrity refresh | PASS: old root reproduced; 212 protected files; only the two-line ownership addition changes the approved root |

The full trusted run passes the tooling suite and every configured gate. The
earlier focused drift check's Windows decoding warning remains a known limit;
the bootstrap's bounded receipt does not expose per-gate warnings.
No complete live acceptance case has run. The [feasibility report](feasibility.md)
contains the measured non-root, network, real Codex and retained-storage probes
and the limits of those results. Follow-up testing demonstrates current-grant
revocation in both directions and rejection of the denied TLS co-host by NGINX,
with real model work through NGINX/CoreDNS and broader packet-header coverage.
NGINX nevertheless fails allowed server-first TCP. A second mitmproxy pass-through
configuration preserves that journey but admits a denied SNI after a TLS retry.
Neither is a complete replacement. Admission and automatic recovery remain
unqualified. K34 explicitly
tests ordinary and managed routes, fresh revocation traffic, non-TLS compatibility
and ClientHello boundary cases. No production package or interface is selected.
The owner approved the provisional inspected HTTP/HTTPS and Cilium trial after
reviewing the supplied research. Squid passes the bounded HTTP authority,
certificate, fragmentation, retry-hello and protected-address tests. Two ambiguous
Host cases are normalized to the permitted URI authority, rather than rejected.
Cilium blocks the tested direct paths, but its policy revocation preserves later
server data on an established connection. Squid reload likewise preserves an
existing response. Exact gateway termination blocks that later data; recovery
restores verified HTTPS. The report records all controls and limits, including
unqualified ECH, real model/auth and production lifecycle behavior.
The provisional acceptance intent now records these tests separately from K01-K35.
Production adoption still requires owner ratification because inspection,
mandatory Cilium and gateway retirement alter the current end-to-end TLS,
CNI-independent and revocation contracts. No production interface is amended.

The trusted invocation used `GITHUB_BASE_REF=main` and:

```text
python -I -B <base-extracted-bootstrap> --repo-root <candidate-checkout> --git-executable <trusted-physical-git> --base-commit 0491cfdb509d3b24b910e1fdd3508a94b7b319ac --head-commit 8d1a6aa1710549dbe8d63a01f9eec1bc94558f7a3
```

Private machine paths are omitted. The external bootstrap is byte-identical to
both the original trusted base and the approved policy base. The latter adds only
CODEOWNERS, its anchor and the audit note to original product baseline
`bd319daa553f6fbd47fc657f3cdf11dbc23304c7`; merging it preserves the complete
WP-026 product delta for validation. No validator or ignored tooling changed.
The receipt records `status: passed`, the exact base/head above, and enforcement
root `sha256:12055e285050c011628d4d72c95554ac0a64b61ebf12cd7f905dbcaa3f46ec5d`.

## Approved ownership integrity refresh

The owner approved these exact rules on 2026-10-08, and they are now present:

```text
/spec/modules/backend-kubernetes/ @emyhrer
/spec/system/interfaces/backend-kubernetes/ @emyhrer
```

They follow the existing backend-docker ownership pair. The existing wildcard
already assigned the same owner. No repository permission,
validator, skill, bootstrap or ignored tool byte changes. The old accepted root
reproduces before the addition:
`sha256:0a88db4ea3999118e9b91c39a9fa4c047307d1fac0360725a6e23d2ddb81a80a`.
The approved current root is:
`sha256:12055e285050c011628d4d72c95554ac0a64b61ebf12cd7f905dbcaa3f46ec5d`.
Reviewed CODEOWNERS SHA-256:
`6d3462c2c1672761d289595690ee076466565d02f75dc9e2da4e92922e5a1255`.
The separately reviewed refresh is recorded in policy commit
`0491cfdb509d3b24b910e1fdd3508a94b7b319ac` and the
[bootstrap audit note](../../../../.github/spec-tools/README.md).

## Remaining entry blockers and unproven claims

- The owner-authorized runtime trial closes the TAP startup blocker: Docker
  build/run/Compose/workspace mounts/localhost, sudo packages and the Codex
  workspace sandbox pass with representative parent network rules installed.
  Tested node/API/metadata/peer denials hold from four origins and the governing
  program remains unchanged. These bounded results and the `--domainname`
  limitation are recorded in feasibility.md; full init is not proven.
- RuntimeDefault still refuses the workspace sandbox. The tested custom runtime,
  device, seccomp and engine proc settings await separate production-contract
  ratification and complete qualification. The existing supervisor also does not
  run under the new non-root contract; its replacement remains unimplemented.
- Strong mechanisms pass bounded Service/DNS/TLS/IP/CIDR/UDP, protected-target,
  IPv6 and policy/engine-loss checks. Follow-up current-grant rules revoke retained
  requests and server pushes, and NGINX rejects the previously permitted denied
  TLS co-host. A real model edit passes through NGINX/CoreDNS at the strong floor;
  517 raw header/fragment/multicast cases cross the namespace edge before rules
  and zero afterward. NGINX fails required server-first TCP; a second pass-through
  configuration admits a denied TLS retry SNI. ECH, other later handshakes,
  live DNS rebinding and the rest of the origin/bypass corpus
  remain unqualified for the current pass-through contract. K33/K35 are blocked on absent production integration;
  K34 has no passing complete verdict. These are feasibility remedies, not
  production fixes or approved package/contract changes.
- The owner-approved inspected trial is a different provisional mode. Its
  bounded Squid HTTP tests pass, and Cilium provides the tested external
  enforcement. Complete revocation requires gateway retirement, not policy
  reload alone. ECH, real model/auth and CA delivery, all origins, lifecycle
  integration, Docker parity and release qualification remain unproven.
  Production inspection/Cilium adoption is not approved by this trial.
- A bounded RWOP/idmapped CSI fixture, cross-node fencing/reattachment and shared
  live-auth storage semantics remain unqualified. Single-node RWO probes do not
  establish these claims. Required automatic real-client paths remain unproven.
- The CODEOWNERS/trust refresh and full specification validation are complete.
  Package owner ratification and the required feasibility remain outstanding.
  No complete runtime, strong containment, release or G12 claim is made.

## Shared Radio contract correction

The owner explicitly requires Radio to keep working on Docker and Kubernetes.
The accepted-base Docker schema omitted Radio while host-control and the current
Rust configuration plan included it. The ten-definition comparison reproduced
that single difference; their identical published fingerprint was therefore false.
Docker provider v5 now includes the existing Radio component, and both copies
publish the recomputed fingerprint
`sha256:35faa7d01665df025eb8a92de42b1210d9df17e22dc5417b1cb17f22a5b8f844`.
The v1 envelope shape stays intact; a mismatched fingerprint is rejected.
No Docker runtime, Radio feature or stored state changes. The checker verifies
definition/fingerprint parity and Radio-bearing requests for both providers.
K31 additionally requires real Radio journeys on both after shared extraction.
