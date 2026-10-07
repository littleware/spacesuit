# WP-026 detailed draft review

Date: 2026-10-07. Reviewed specification commit:
`2f9dcfdb7dd98cb99bc0ffb624fa185baee0de81`, based on
`bd319daa553f6fbd47fc657f3cdf11dbc23304c7`.
Tracking: [issue #175](https://github.com/littleware/spacesuit/issues/175) and
[draft PR #176](https://github.com/littleware/spacesuit/pull/176).

**Verdict: changes required before design ratification or implementation.**
This report records a self-review of the captured draft. It does not change
requirements, approve a different scope, or constitute independent owner review.
The six findings below remain open. No Kubernetes runtime or client case was run.

## Findings

### R1 — P1: The prescribed file mount cannot satisfy the live-replacement case

Locations: [hosting design](../../../modules/backend-kubernetes/specs/SPEC-BACKEND-KUBERNETES-001-HOSTING.md),
lines 297–312; [K16](../../../work-packages/026-kubernetes-hosting/acceptance.md#k16),
lines 370–374; FR-BACKEND-KUBERNETES-003-INPUTS.

The draft requires an exact selected file mounted using Kubernetes `subPath`,
forbids exposing its parent, and requires source atomic replacement plus live
upstream auth write-back. Linux kubelet implements this with a bind mount of the
opened file. Replacing the source pathname does not retarget that mount. This
is inherent to the prescribed mechanism, rather than an ordinary CSI capability
that can be selected during qualification. The upstream
[subPath implementation](https://github.com/kubernetes/kubernetes/blob/v1.36.0/pkg/volume/util/subpath/subpath_linux.go)
and [design explanation](https://kubernetes.io/blog/2018/04/04/fixing-subpath-volume-vulnerability/#the-solution)
support that conclusion; no live mount experiment was performed here.

The fail-closed rule correctly rejects an incompatible binding, but the required
positive live-file/atomic-replacement row would then have no demonstrated
realization in the declared baseline. The owner must choose whether to narrow
that capability or approve a concrete mechanism preserving exact-file authority.
Do not silently expose the parent directory or substitute copy semantics.
Verify the selected resolution against both source rename and real upstream
refresh before restoring a positive support claim.

### R2 — P1: K24 requires mutually inconsistent Pod identities

Locations: hosting design lines 342–343 and 480–491;
[K24](../../../work-packages/026-kubernetes-hosting/acceptance.md#k24), lines 486–490.

The coordinated backup stops selected environments through the normal lifecycle.
That lifecycle scales their StatefulSets to zero and deletes their Pods. K24 then
requires environment Pod UIDs to stay unchanged while following that same
procedure. Restarting those environments creates new Pods, even when the logical
environment, claims, thread and host identity are preserved.

Specify separate observation points and availability expectations for a system
component upgrade and a coordinated stopped-environment backup/upgrade. For a
quiesced full upgrade, assert retained logical/storage/thread identities and
explicitly changed Pod UIDs. Any uninterrupted system-only upgrade claim needs
its own compatible backup and rollback procedure. Do not weaken the stopped-store
backup requirement implicitly to make the current test pass.

### R3 — P2: Kubernetes serialization narrows existing logical identifiers

Location: [provider schema](../../../system/interfaces/backend-kubernetes/schema.json),
lines 81–85 and 519–535. Baseline: `runtime-controller.schema.json` definition
`id` and `EnvironmentInstanceId` in `crates/spacesuit-core/src/environment/contract.rs`.

Existing Controller IDs permit up to 128 characters, uppercase and colons, and
allow trailing punctuation. The Kubernetes copies allow at most 64 lowercase
characters and require an alphanumeric final character. The existing valid
session `qa_` is therefore rejected by the proposed provider environment
selection. Runtime IDs such as `runtime:qa`, `Runtime-A`, and a 65-character
lowercase ID are also accepted by the current contract but rejected here.

Reuse the existing logical ID and session types. Apply Kubernetes naming/label
constraints only to their resource representation, using the draft's explicit
hash mapping. If a logical identifier restriction is intentional, it needs an
explicit compatibility decision. Add boundary examples shared with the existing
contracts instead of testing only short fixture names.

### R4 — P2: Background operation cannot verify both namespace UIDs as promised

Locations: FR-BACKEND-KUBERNETES-001-INSTALL lines 23–25; hosting design
lines 167–175 and 270–274.

The installation requirement binds every operation to both namespace UIDs. The
Controller's only namespace identity grant covers the workload namespace, and
the design explicitly assigns the two-namespace check to native preflight. A
background Slack operation with all native clients offline consequently has no
specified authenticated observation of the current system namespace UID.
Restoring retained system state/configuration into a recreated system namespace
can leave its recorded UID unchanged while its actual UID differs.

Define the authoritative check for this path before approval. One bounded option
for review is exact-name Namespace GET permission for both installation
namespaces, with both comparisons required during Controller startup/admission;
this does not require system Pod or Secret access. Another boundary would need
an explicit requirement amendment. Add a recreated-system-namespace test that
uses the background path without relying on a native preflight rejection.

### R5 — P2: Owners have no specified input path for cluster PVC bindings

Locations: [provider interface](../../../system/interfaces/backend-kubernetes/IFC-BACKEND-KUBERNETES-PROVIDER-001.md),
lines 72–85; hosting design lines 276–310; K16 lines 364–365.

`ClusterInputBinding` and the provider's `sourceBindings` array define an internal
representation. The closed runtime profile and deployment document have no place
for these bindings; public project configuration is declared unchanged; and the
specified registration command accepts only the project path. No owner-authored
file, command argument, or existing configuration mapping is defined to deliver
a binding into private preparation. K16's instruction to register an exact
binding cannot be executed from the specified user surface without inventing an
additional interface during implementation.

Define that authoring and selection surface now, including how each binding
joins the existing validated projection/auth target, how it is refreshed, and
how ambiguous or duplicate bindings fail before reading data. Add one complete
synthetic registration example and its negative case. Keep it private owner
preparation and outside the remote Hub request surface.

### R6 — P2: The command checker omits the required label hash mapping

Location: [acceptance.py](../../../work-packages/026-kubernetes-hosting/acceptance.py),
lines 145–148. Related contract: hosting design lines 250–255.

The schema accepts a 64-character RuntimeId, but `Cluster.selector` inserts it
literally into `spacesuit.runtime`. The design requires IDs longer than 63
characters to use `h-` plus the specified digest. A conforming implementation
therefore cannot be discovered by this checker, and the literal label selector
also exceeds Kubernetes' label-value bound. The live command subchecks fail for
a valid QA profile before testing the intended behavior.

Use the exact specified label encoding for every identity in the selector.
Validate the 63/64-character boundary and a non-label logical ID. A local
in-memory reproduction of the actual checker constructor accepted the profile
and produced a 64-character unencoded selector; it invoked zero external
commands. The [Kubernetes label contract](https://kubernetes.io/docs/concepts/overview/working-with-objects/labels/#syntax-and-character-set)
defines the resource constraint.

## Existing validation and readiness blockers

The CODEOWNERS check was rerun against the published draft and fails for exactly
these missing entries:

```text
/spec/modules/backend-kubernetes/ @emyhrer
/spec/system/interfaces/backend-kubernetes/ @emyhrer
```

These protected-file changes and their integrity refresh must follow the
[trusted bootstrap procedure](../../../../.github/spec-tools/README.md), then full
validation must pass. The [specification delivery report](specification.md)
also records the earlier Windows UTF-8 comparison limitation and failed full
validator/tool-test run. This review does not supersede those results or claim
a passing full gate. No trust anchor, validator, or protected policy was changed.

T001 still requires the owner decision, reconciled interface revisions and
trusted validation before production implementation. G12 and every live
K01–K32 result remain unaccepted/NOT_RUN. The 32-case catalog contains test
intent and operator/client procedures; the executable checker supplies only
five named command subchecks and cannot establish complete runtime acceptance.

## Checks performed for this review

- Re-read the package, detailed design, interface/schema/examples, threat model,
  test procedures, shared scope/gate changes and directly affected existing
  lifecycle, projection, identity and command contracts.
- `python -I -B spec/work-packages/026-kubernetes-hosting/acceptance.py check`:
  PASS, 5 valid examples, 13 rejection examples, 32 linked scenarios, zero live cases.
- Compared current and proposed ID schemas: four current-valid RuntimeId inputs
  rejected by the new schema. Inspected the current session parser for `qa_`.
- Constructed the actual checker with a synthetic valid 64-character RuntimeId
  and stubbed command output: confirmed unencoded selector; zero external calls.
- Extracted the K05 Python fixture sources in memory and compiled both: PASS.
  This checks syntax only, not the real Codex task.
- `python -I -B bin/spec-tools validate codeowners --profile agent`: FAIL for the
  two missing mappings above. `git diff --check`: PASS before publication.
- Confirmed PR #176 is a draft at the reviewed commit and no hosted workflow
  ran for this branch. No build, cluster resource, credential, or client changed.

## Review decisions to resolve first

The broad component split remains consistent with the requested direction:
existing Controller authority and journal, separate Hub credentials/state, one
primary/app-server per environment, and transient native clients. The explicit
unsupported-capability and uncertain-recovery rules are useful boundaries.

Resolve R1's live-file capability and R2's upgrade availability contract first;
then close the owner-input and namespace-verification gaps. Reconcile identity
schemas and checker selectors with those decisions, complete the protected
ownership review, and rerun trusted validation. Preserve the failed or unproven
claims visibly until those steps are complete.
