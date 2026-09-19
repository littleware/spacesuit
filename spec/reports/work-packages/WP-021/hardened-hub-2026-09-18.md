# Hardened Hub verification and native network replay

Result: the bounded Hub verification correction and native network replay
pass. Complete live-client, G10 and G9 qualification remain open.

The approved Wolfi image inherits
`SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt`. Native verification
previously accepted only a PATH entry, so replacing the Hub started a healthy
service but rejected it before restoring recorded project networks. The
predicate now requires exactly one PATH and permits at most one exact image
CA entry. It still rejects other variables, duplicate entries, substituted
CA paths and missing PATH, and preserves the remaining identity, authority,
mount, capability and network checks.

## Native Windows evidence

The fixed CLI and Controller were built from
`0381e6375630a898791542977c8af64c94d739b7`; the test-only cleanup amendment
uses portable `rm -f` while retaining deletion and absence assertions.
Docker Desktop context: `desktop-linux`.

- `cargo fmt --all -- --check`, strict workspace Clippy and full workspace
  tests passed at `0381e637`: 972 passed, zero failed, 16 explicitly ignored
  external-runtime cases. Final revision checks accompany the pull request.
- `spacesuit radio ensure --image
  spacesuit-radio-hub@sha256:475aca69d85ff312a657c867c49a9dc9ea20da94beaecb07ada6c37efa7d4992`
  passed and restored both recorded project network memberships.
- `spacesuit radio remote-lifecycle enable --image
  spacesuit-runtime-controller@sha256:655ccf4aca053628a690675fbe7a55600f62c5d4d2a8f7cba72bd4ca52ed00b9`
  passed; both services are healthy. Trivy 0.70.0 found zero high/critical
  vulnerabilities and zero secrets in the corrected Controller image.
- One earlier Controller enable attempt hit the native environment-set lock.
  Later diagnostic snapshots showed it available with no open processes;
  those observations do not identify the original holder. No speculative
  retry policy or product lock change was added.

The real provider replay used:

```text
SPACESUIT_WP010_DOCKER_CONTEXT=desktop-linux
SPACESUIT_WP010_DOCKER_IMAGE=spacesuit-project@sha256:c520cebccdd8af5bf00603f4c94d67748175f8554584ddcefe443895c2eee389
cargo test --quiet --locked --package spacesuit-provider-docker --test docker_foundation_smoke native_docker_enforces_the_network_policy_in_the_primary_namespace -- --ignored --exact --nocapture
```

Result: one passed, zero failed or ignored, 258.36 seconds. The test exercises
allowed and forbidden network origins, peer isolation, authenticated Hub SSH,
app-server exchange, lifecycle changes and ownership-scoped cleanup. The first
replay reached cleanup but failed because BusyBox rejects `rm --force`; the
two exact test-owned temporary key directories were removed before the full
passing replay. No private-engine option was selected for this run.

## Remaining claims

Network membership recovery and the synthetic SSH/app-server replay do not
prove recovery of existing user conversations. A separate fresh native
launch against the corrected base still fails after workspace creation and
Codex setup. That failure and the earlier uncertain Slack Fresh creation
remain under investigation. No live-client completion, physical-platform
verdict, sustained-use threshold or final release is claimed.
