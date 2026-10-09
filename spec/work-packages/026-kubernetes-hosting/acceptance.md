# WP-026 executable acceptance procedures

These procedures define the required observable behavior of the future
implementation. `acceptance.py check` executes now without a cluster. Product
commands using `--runtime-profile`, `--registered-project` and `ssh-proxy` are the target
CLI contract defined by this package and must be implemented before live runs.
No product command or Kubernetes test has been executed by authoring this file.

`scenarios.json` is the ordered required catalog and TESTCASE mapping. Run all
K01-K35; run the command subchecks plus every assertion of their full case.
All actions run automatically, including actions through real clients and
owner administration. Follow [the local k3d automation contract](automation.md).
A missing automated path is BLOCKED, never a manual fallback or a substituted
client result.

## Provisional inspected-mode feasibility screen

The owner approved a bounded T001 investigation of mandatory HTTP/HTTPS
inspection using Squid, with Smokescreen as an alternative, and Cilium as a
possible Kubernetes enforcement owner. This screen does not amend the current
K01-K35 contract, replace its end-to-end TLS/CNI-independent tests, or authorize
production implementation. Record results in the
[feasibility report](../../reports/work-packages/WP-026/feasibility.md).

Use only synthetic traffic and a temporary CA whose signing key stays in the
separate gateway. Keep the workload non-root, without capabilities, escalation
or an API token. State process, memory, scratch and cleanup bounds before
installation. Exercise upstream packages and configuration; add no first-party
proxy, DNS parser or packet engine.

Prove allowed HTTP/HTTPS with returned fixture content, then denied authority
changes on retained connections, fragmented TLS, the changed retry ClientHello,
invalid upstream certificates even with client verification disabled, hostname/IP
normalization, CNAME and live rebinding to protected addresses. Record HTTP
canonicalization separately from strict rejection. Test unsupported/raw traffic,
direct bypasses and wrong-peer/forged-header identity. Keep healthy positive
controls and independent counters; unavailable controls are UNVERIFIABLE.

Test startup closure, invalid policy updates, agent and gateway loss, and
revocation in both directions. A fresh request alone is insufficient: hold a
response open and trigger new server bytes after the accepted policy revision.
If policy reload preserves an existing stream, record that result and separately
test exact gateway termination, observed container exit and recovery. A manual
mechanism probe does not qualify automatic product fencing or admission.

ECH, HTTP/2 and other protocol claims require their own successful controls;
unsupported traffic must never obtain an opaque-tunnel exception. Model/auth
compatibility, CA delivery, Docker realization and production lifecycle remain
separate proof obligations. Remove only exact owned trial resources and retain
concise results, not a generated evidence corpus.

## Fixtures, commands and verdicts

Freeze the candidate commit, signed image digests, Codex/client versions,
Kubernetes 1.36 patch, CNI/CSI versions, StorageClass, cluster network facts,
node/runtime/kernel and fencing/backup commands. The first required cell is Linux
amd64 workers and Windows native clients. Additional advertised minors,
architectures and native platforms each require their own complete cell. Real
Slack and phone remain required. Use one local k3d cluster with one server and
two agents for K21; a single-node mechanism probe cannot qualify recovery.

Use three dedicated `spacesuit-qa-` namespaces for system, workloads and the
namespace engine. Test storage belongs to a separate QA infrastructure namespace
outside Controller authority. Check namespace and object UIDs against the private
fixture inventory before faults or cleanup. Keep foreign canaries and use at most
two projects and three environments. Do not clean up by label selection alone.

The owner provides qualified RWOP CSI with idmapped ext4/xfs semantics, SQLite
WAL/fsync/rename/locking, an approved default user-namespace runtime profile,
the namespace engine, trusted image pulls and exact-name Namespace GET rights.
Disable CNI NetworkPolicy enforcement throughout the required network tests.
Radio-enabled fixtures also need private control TLS and approved Slack/Codex
credentials. Missing runtime, storage or client proof is BLOCKED. NFS cannot
qualify default user-namespace or Codex-home storage; local-path RWO cannot
substitute for RWOP/cross-node acceptance.

Start the ordinary fixture with `spacesuit init` and leave its generated files
unchanged. Use its published prebuilt primary image without a local build. Keep
the generated raw-engine grant, logical container storage, passwordless sudo and
Codex update default. Freeze the generated file digests and verify them again in
K04. A private runtime profile and explicit source bindings are owner context,
not edits to the public project configuration. Tests of strong mode or an
individual nondefault input use an explicitly identified fixture variant;
they cannot replace the unedited-init case.

The synthetic Python application uses tooling supplied by the fixture image or
installed through its required sudo path. Keep private profiles, kubeconfigs,
credentials, user content and raw transcripts out of reports. Authentication
disclosure tests use synthetic canaries.

Set the following shell inputs to the installed candidate, private profile,
initialized fixture and reviewed Kustomize overlay. These are test inputs,
not product environment-variable requirements:

```powershell
$ErrorActionPreference = 'Stop'
$Spacesuit = $env:SPACESUIT_QA_BINARY
$Profile = $env:SPACESUIT_QA_PROFILE
$Project = $env:SPACESUIT_QA_PROJECT
$Deployment = $env:SPACESUIT_QA_DEPLOYMENT
$Overlay = $env:SPACESUIT_QA_OVERLAY
foreach ($value in @($Spacesuit, $Profile, $Project, $Overlay, $Deployment)) {
  if ([string]::IsNullOrWhiteSpace($value)) { throw 'Missing explicit QA input' }
}
$Target = Get-Content -LiteralPath $Profile -Raw | ConvertFrom-Json
$Installation = Get-Content -LiteralPath $Deployment -Raw | ConvertFrom-Json
$Engine = $Installation.networkEngine.namespace.name
$Sys = $Target.systemNamespace.name
$Work = $Target.workloadNamespace.name
$ProjectId = 'wp026-fixture'
$Session = 'qa-wp026'
function k {
  & kubectl --kubeconfig $Target.kubeconfigFile --context $Target.context `
    --request-timeout=30s @args
  if ($LASTEXITCODE -ne 0) { throw 'Kubernetes command failed; inspect privately' }
}
function s {
  $forwarded = @($args)
  if ($args.Count -eq 1 -and $args[0] -is [Array]) { $forwarded = @($args[0]) }
  $verb = $forwarded[0]
  $tail = @($forwarded | Select-Object -Skip 1)
  $selector = if ($verb -in @('status', 'stop', 'remove')) { '--project' } else { '--registered-project' }
  & $Spacesuit --runtime-profile $Profile $verb $selector $ProjectId `
    --session $Session @tail
  if ($LASTEXITCODE -ne 0) { throw 'Product command failed; inspect privately' }
}
foreach ($ns in @($Target.systemNamespace, $Target.workloadNamespace, $Installation.networkEngine.namespace)) {
  $actual = k get namespace $ns.name -o json | ConvertFrom-Json
  if ($actual.metadata.uid -ne $ns.uid) { throw 'Namespace identity mismatch' }
}
```

The automation consumes bounded helper output privately and records only
assertion results, never complete output in reports.
Use direct candidate commands for expected failures so a nonzero exit can be
asserted. Never record the complete result to evidence by shell redirection.
`s` applies only to commands with an environment selector; project registration,
Radio setup, installation and doctor use their normal command shape explicitly.
Pass an argument separator as array data, for example
`s @('exec', '--', 'python3', '--version')`. Bare `--` is consumed by Windows
PowerShell 5.1 when calling a function and cannot be used at those call sites.

For primary replacement, use this UID-preconditioned helper after inspecting
the exact object. Its JSON temporary file contains only synthetic fixture IDs:

```powershell
function Remove-QaPod($Namespace, $Name, $ExpectedUid) {
  if ($Namespace -notin @($Sys, $Work)) { throw 'Outside QA namespaces' }
  $pod = k -n $Namespace get pod $Name -o json | ConvertFrom-Json
  if ($pod.metadata.uid -ne $ExpectedUid) { throw 'Pod changed' }
  $options = @{apiVersion='v1'; kind='DeleteOptions'; gracePeriodSeconds=60;
    preconditions=@{uid=$ExpectedUid}} | ConvertTo-Json -Depth 4 -Compress
  $temp = [IO.Path]::GetTempFileName()
  try {
    [IO.File]::WriteAllText($temp, $options)
    k delete --raw "/api/v1/namespaces/$Namespace/pods/$Name" -f $temp
  } finally { Remove-Item -LiteralPath $temp }
}
```

Start each case with known healthy preconditions unless it specifically tests
failed admission. Restore a fault before continuing. A failed assertion is FAIL;
missing prerequisite/proof is BLOCKED; untouched case is NOT_RUN. No case is
optional. If collaboration is not advertised, K29's default-off/negative branch
is required and the enabled branch is explicitly outside that release claim.
Advertising collaboration additionally requires all enabled K29 steps and G11.

Unless a case specifies a stricter bound: installation/startup 300 s; ordinary
healthy Pod recovery 180 s; individual API I/O 30 s; fenced-node recovery 300 s
after storage is available. Native wait expiry reports the still-inspectable
operation. It never authorizes a second creation or a forced deletion.

Retain one concise table: case/cell, exact command or native action, expected
and observed result, verdict, timing, sanitized identity equality/inequality,
cleanup and defect reference. Include 20 scalar samples for each K25 percentile.
Do not retain raw API dumps, model output or complete stores. Freeze results at
one candidate revision; changes to a tested behavior invalidate its evidence.

<a id="k01"></a>
## K01 - Install the existing components

1. Render and inspect `k kustomize $Overlay`; review the diff using the direct
   invocation below. Exit 1 means a difference, not a successful apply; the
   ordinary `k` helper intentionally accepts only exit 0.

   ```powershell
   & kubectl --kubeconfig $Target.kubeconfigFile --context $Target.context `
     --request-timeout=30s diff -k $Overlay
   if ($LASTEXITCODE -notin @(0, 1)) { throw 'Kubernetes diff failed' }
   ```

   Confirm one Controller StatefulSet and a Hub StatefulSet only when Radio is
   enabled, replicas 1, OnDelete and independent RWOP claims. Confirm the mandatory
   non-root namespace-engine DaemonSet, exact RBAC and no public Service/Ingress.
2. Apply `k apply -k $Overlay`. Wait for the selected Controller/Hub and engine Pods to become
   Ready, then run `& $Spacesuit --runtime-profile $Profile doctor inspect --format json`.
3. From an owner client, inspect empty runtime inventory through the existing
   list/status path. Establish private admin and authenticated Hub control.
   Verify no environment Pod/claim exists yet and no workstation daemon runs.
4. PASS: every selected logical service honors its contract in <=300 s with pinned
   imageIDs, correct state mounts, own-only credentials and no extra process.
   Pod readiness alone is insufficient. Retain installation for subsequent cases.

<a id="k02"></a>
## K02 - Reject an invalid target or prerequisite

For each independent input below, copy the private QA profile/overlay, change
only that input, run doctor and attempt register/launch, then discard the copy:
wrong context/RuntimeId, replaced or omitted namespace UID in any of the three
scopes, unsupported version/IP family, missing RBAC, unavailable RWOP/idmapped
storage, unavailable engine/namespace mount or qualified user-namespace runtime,
wrong architecture/signature and expired API credential. Non-enforcing CNI is a
required successful installation control, not an unsupported prerequisite. Keep a known
working control target to distinguish outage from denial.

PASS: the applicable interface reason code appears before project execution or
credential materialization. Target/schema/permission failures have zero workload
effects. Active capability failures may leave only the exact journaled,
credential-free admission fixture, which must be cleaned up by owned identity.
`doctor inspect` performs no mutation and cannot prove namespace-engine or CSI
semantics from a class/plugin name. Actual capability proof belongs to launch
admission and K14-K16/K21 qualification. Unknown capability remains BLOCKED.

Also recreate the disposable system namespace under the same name while retaining
the old fixture configuration and Controller state. With every native client
offline, attempt the background Slack lifecycle path. Controller startup/admission
must report K8S_TARGET_MISMATCH before effects because the system UID changed.
Repeat with the workload and engine namespaces and with a denied/unavailable Namespace GET;
the latter is an uncertainty/permission failure, never proof of a matching UID.
For a temporary read outage with already-running default-allow work, verify its
Pod/app-server identity and work remain intact while new effects are blocked.
Inject namespace replacement between the identity read and a subsequent
mutation. Recheck before credential release/project execution; preserve any
uncertain effect for exact reconciliation and prove no automatic adoption,
blind retry or cleanup in the replacement namespace. Restore only fixture
resources through explicit owner authority. These checks apply to the baseline,
independently of strong-network qualification.

<a id="k03"></a>
## K03 - Repeat installation and disable Radio

Reapply the unchanged reviewed overlay twice; compare system/store UIDs and
RuntimeId. There must be no duplicate journal, Hub or token rotation caused by
apply. On a separate Radio-disabled QA installation, apply the disabled overlay:
only the Controller exists, no control TLS listener/Hub credential projection
exists, and CLI launch/exec/stop still work. Enable Radio through the existing
owner setup after explicit provisioning; existing environment identity survives.
Remove only the second test installation's compute after its scopes are stopped.

<a id="k04"></a>
## K04 - Complete the unedited init journey

Run the installed candidate's `spacesuit init` in a new empty fixture and retain
only digests of its generated files. Register the unchanged project:

```powershell
& $Spacesuit --runtime-profile $Profile project register --project $Project --format json
if ($LASTEXITCODE -ne 0) { throw 'Registration failed' }
k -n $Work get pods,statefulsets,pvc,services
```

Registration resolves the published primary image and selected private inputs
without building, creating environment compute/claims or requiring local Docker.
Repeat registration: one current definition, existing work unchanged, and a
second client can select the registered ID without the original checkout.
The checker supplies only this no-compute subcheck.

Launch that exact project. Complete K05's real Codex edit and independent test,
then use agent sudo to install and execute a small OS package. Verify UID 0 maps
to an unprivileged node UID. Through the exposed Docker endpoint, build a small
image from `/workspace`, run it, run a two-service Compose fixture, exercise a
workspace bind mount and reach a published port on localhost. Externally check
the expected file and HTTP response; daemon startup/version is insufficient.

From the ordinary user, sudo root and nested containers, attempt to change the
Pod namespace program and access peer, node, hosting API/runtime and metadata
targets with known-positive controls. All protected paths remain denied. Inspect
the actual daemon and mapping-helper credentials: Spacesuit machinery is non-root
and no process has NET_ADMIN/NET_RAW over the parent Pod namespace. Verify all
generated project file digests remain unchanged. Every assertion is required;
missing Docker, sudo or sandbox behavior makes this case FAIL/BLOCKED.

<a id="k05"></a>
## K05 - Launch reuse and perform useful work

Run `s launch --format json`; inspect imageID, Pod/claims, application readiness,
environment generation and exactly one app-server. Prepare a tiny synthetic
repository through literal owner exec:

```powershell
$fixtureCode = @'
from pathlib import Path
p = Path('/workspace')
(p/'total.py').write_text('def total(values):\n    return 0\n')
(p/'test_total.py').write_text('import unittest\nfrom total import total\nclass Check(unittest.TestCase):\n    def test_values(self):\n        self.assertEqual(total([2, 3]), 5)\n        self.assertEqual(total([-2, 1]), -1)\n        self.assertEqual(total([]), 0)\n')
'@
s @('exec', '--', 'python3', '-c', $fixtureCode)
s launch --connect
```

Automatically submit the deterministic edit request through the real official
Codex CLI, asking it to fix `total.py`, run the tests and explain the result.
Also exercise `spacesuit codex` headlessly and its supported resume path as
defined in automation.md; that separate path does not prove the managed
app-server. Outside the model response run
`s @('exec', '--', 'sh', '-lc', 'cd /workspace && python3 -m unittest -q')` and inspect the actual
file diff. Record only exact thread identity equality and test outcome.
Repeat launch twice: Pod UID, thread, app-server process generation and claim
UIDs stay unchanged while healthy. `acceptance.py run` checks reuse plus fsynced
synthetic markers; the real task and external test remain mandatory.

<a id="k06"></a>
## K06 - Fresh occupancy replay and concurrency

With all native clients offline, automatically invoke the existing real Slack
Fresh action, complete upstream authentication/useful work, and then request
the occupied fixture name;
expect RTC_CONFLICT and zero mutations. Submit two simultaneous Fresh requests
for one new session name from separately authorized clients. Exactly one
environment/claim pair wins; the other gets the current bounded conflict.
Through the existing contract-test request seam, replay one exact operation ID
and intent five times, then reuse its key with a different digest. The former
returns one original outcome; the latter fails. Inspect one quota reservation,
one set of handles and no second writer. Remove only the new test session.

<a id="k07"></a>
## K07 - Retain workspace and Codex state through stop/start

Write/fsync distinct small markers in `/workspace` and the actual `CODEX_HOME`;
save a Git change, exact thread and upstream enrollment. Run `s stop`, observe
zero primary Pods and retained StatefulSet replicas 0 plus the same two PVC UIDs.
Restart Controller and verify it does not resurrect this session. Run
`s launch --format json`, then externally verify both marker digests, saved Git
change and same-thread continuation. Host keys/pairing persist; compute/process
generation advances. No uncertain prompt is submitted again. Checker subchecks
cover markers/claims only. Clean only the synthetic marker files.

<a id="k08"></a>
## K08 - Continue from Slack with client A offline

Enroll the existing real Slack app and project route with private owner setup.
In the K05 thread, ask a second useful edit: add a test for `[4, -4, 8]`, fix any
failure and run tests. Automatically terminate client A and its API forwarding process while the
task is active; verify that both are gone before the next action. In the same Slack task
attachment read progress, send a follow-up, exercise native steer/interrupt
and resume, and receive the final result. Verify the changed file and test
result through independent client B exec. PASS requires actual useful work on
the exact original thread/environment; Slack delivery or a bot echo alone fails.

<a id="k09"></a>
## K09 - Continue the same thread from client B and phone

Give B its own authorized profile; install no Docker and copy no project
checkout. Launch/connect by registered ID, then use the generated SSH alias in
official Desktop. B and Slack select the original thread and inspect K08's
actual workspace change. Pair the phone through the existing Remote flow and
continue that thread with another small test/edit. Keep one client connected
while another connects; accept upstream coexistence or clean displacement with
exact-thread reconnection, never a Spacesuit presence gate or second app-server.
Close tunnels and reconnect: no resource leak or lifecycle mutation. Run the native portions on Windows in the first cell; repeat them on each
additional advertised native platform. Retain no pairing code in evidence.

<a id="k10"></a>
## K10 - Edit and test through VS Code SSH

Open the generated, host-key-pinned SSH alias using VS Code Remote SSH, select
`/workspace`, edit a synthetic test and run it in the remote terminal. Confirm
that CLI and Slack see the same file change and thread workspace. Disconnect
and reopen VS Code while a Codex task continues. Pod/app-server/claims remain
the same. Test a mismatched host key: attachment fails rather than accepting a
new key silently. No local Docker/Dev Containers path is required for this cell.

<a id="k11"></a>
## K11 - Replace the primary Pod safely

With K07 markers and a completed real task, select the exact fixture Pod and
call `Remove-QaPod $Work <name> <observed-uid>`. Observe old termination before
the new writer, repeated trusted admission and both original PVC UIDs. Within
180 s externally verify digests, Git state and useful same-thread continuation.
Repeat with an unacknowledged turn; report its uncertainty and zero automatic
replay. `acceptance.py run` supplies the graceful replacement/marker subcheck.

<a id="k12"></a>
## K12 - Recover Hub and Controller independently

During a real environment task, separately crash the existing Hub process,
Controller process, Hub Pod and Controller Pod, restoring each before the next.
For Pod cases use `Remove-QaPod` on its exact UID; for process cases terminate
only its known PID through owner API exec, never a name-wide kill.
The other service and environment Pod UIDs remain unchanged. Hub restart
recovers acknowledged delivery/routes without duplicates; Controller restart
recovers journal, pending reservations and stopped intent. CLI/environment
work continues during Hub loss; already-admitted work in both modes continues under its installed kernel
program during Controller loss; new admission remains closed under K35; new lifecycle reports unavailable.
Reconnect a default-allow client to the same freshly inspected admitted boot
without lifecycle or credential effects. An unknown/restarted boot fails, and
a new strong attachment with degraded enforcement is refused while its existing
healthy connection continues. Recover <=180 s and prove a
new useful task plus current status afterward.

<a id="k13"></a>
## K13 - Recover lost replies and interrupted turns

In provider contract tests, drop the response after each admitted create,
resource patch and UID-delete effect, then restart/retry the Controller request.
Run the same boundaries against the live API through the candidate's existing
test transport seam or a private disposable network fault; do not add a product
proxy. Compare intended digest, returned object UID and resourceVersion.
There is one effect and one reservation; a foreign same-name replacement is
never adopted/deleted. Submit an actual task writing a small increment canary;
disconnect before its outcome and reconnect. Inspect the counter, thread and
uncertainty rather than resubmitting. Zero duplicate turn executions is required.

<a id="k14"></a>
## K14 - Separate credentials and API authority

Using owner inspection, enumerate mount paths and service-account projections
without printing Secret data. Hub receives only Hub state/client TLS; Controller
only its state/server TLS/projected API token; primary receives neither.
From the primary (including default-mode agent sudo root) and Hub, attempt token-file
reads, runtime API mutations, system-state reads and forbidden mounts. All fail.
As the Controller account, test the exact RBAC allowlist with administrator
impersonation only in the test client: no system-namespace content reads, Secret read,
RBAC write, namespace list, nodes/proxy, token issuance, ephemeral-container
injection or wildcard effect. Exact GET of all three configured Namespace objects
succeeds; GET of an unrelated Namespace and namespace list/watch/mutation fail.
The three allowed objects include metadata/status, not their namespaced contents. Verify
actual API denial, not only `auth can-i`; create permission's namespace-wide
indirect mount authority is the documented trust boundary.

<a id="k15"></a>
## K15 - Enforce baseline network and peer isolation

With CNI NetworkPolicy enforcement disabled, run two projects and two independent
environments in one project. From the runtime user, default-mode sudo root,
project hook, app-server, ordinary exec and rootless nested containers, attempt
peer SSH/control, system/engine destinations, hosting API/runtime, node and
configured metadata addresses. Use reachable positive controls, all applicable
protocols and a real IPv6 control path before installing the IPv4 cell's IPv6
denial. Merely lacking a route or credential is not network-denial proof.

Ordinary permitted Internet traffic, installation DNS, owner SSH over API
port-forward, exact authorized Hub SSH and localhost Docker publications work.
Attempts to change the governing namespace/rules, gain Pod NET_ADMIN/NET_RAW,
escape into node namespaces or expose an ungoverned attachment fail. Confirm
the actual normalized program and its complete physical binding before admission.

Missing, stale or mismatched engine/read-back/probe evidence keeps the supervisor
closed before credentials, hooks or private-engine startup. Test optional outer
NetworkPolicy deletion/broadening: the namespace program still enforces denial.
K33-K34 add restricted routing proof; K35 tests drift, component loss, restart
and cleanup in both modes. Baseline observations never produce a strong receipt.

<a id="k16"></a>
## K16 - Honor copy live RO RW and auth inputs

For each row create a dedicated tiny synthetic source, register its exact private
binding, launch, perform the action, then verify both source and destination:

Also register a tiny remote-clone workspace at a fixed commit in an authenticated
private repository. Supply credentials only through the existing selected Git
authentication input, disconnect the registering native client, and launch from
the other authorized client. Verify the exact commit, a real Codex edit and an
independent test. No credential may appear in Git remotes, process arguments,
logs or the retained report. Retained replacement preserves that changed
workspace without recloning. K18 covers denied credentials and partial-clone cleanup.

| Input | Action | Required result |
|---|---|---|
| copy RO and copy RW | Change host source after capture; attempt primary write | Source never changes from primary; RO denies write; copy changes only after explicit refresh |
| PVC live RO file/directory | Write in place to the selected source; read and attempt write in primary | Bound file bytes visible; write denied; siblings inaccessible |
| PVC live RW file | Perform serialized in-place writes from both ends; replace source pathname by atomic rename, then explicitly recreate retained compute | Both holders see writes to the bound file; replacement is observed only after explicit rebinding; no parent exposure |
| PVC live RW directory | Replace a child inside the selected directory | The new child is visible; no path outside the declared directory becomes accessible |
| manual host refresh | Disconnect the laptop, update the synthetic PVC file from a bound environment, then reconnect/attach; explicitly refresh from the selected host source afterward | Reconnection leaves the cluster bytes untouched; explicit refresh updates the same file object and both existing mounts observe the new value; no automatic reverse sync |
| copy auth | Refresh selected private bytes then restart/reconnect | Upstream authentication works; source not written back |
| environment-local auth | Log in only inside the environment, without a host/PVC live binding | Clients offline do not break valid upstream renewal; home persists |
| qualified live auth | Exercise the pinned upstream version's real refresh/write-back, then reconnect and perform the deterministic edit/test | Exact-file in-place semantics preserved; unsupported upstream file-replacement behavior visibly blocks qualification |
| shared live auth | Run two environments against the same selected cluster auth file; exercise actual upstream refresh/write-back, including concurrent use, then continue each real edit/test with the native client offline | Both bind the same exact RW file and see refreshed state; existing authentication behavior is preserved, while all other Codex-home/workspace/history state stays separate |

For explicit host refresh, interrupt an upload before the complete bounded value
is validated: the selected target must remain unchanged. Interrupt the helper
during a write or lose its completion reply: report the actual failed/uncertain
outcome and reconcile the existing operation, without blindly replaying old
bytes over a subsequent cluster change. Verify exact helper cleanup and no
exposure of sibling sources. Use synthetic values for all byte comparisons.

Test wrong claim UID, wrong namespace, missing entry, traversal, symlink escape,
unsafe target, incompatible access/idmapping mode, NFS default-mode input and
laptop live path. Verify fsGroup/idmapping ownership without a root chown init. All fail before
credentials/project code. Remove environment resources; external source claims
and unselected siblings remain. Use synthetic values except the bounded real
upstream auth check; retain only outcome booleans.

<a id="k17"></a>
## K17 - Reject unsupported capabilities and malformed authority

Run schema examples with `acceptance.py check`, then replay corresponding bad
documents at actual preparation/provider entry points. Also select strong mode
with raw/private engine or elevation, both independent engine grants, durable
private cache, an explicit native engine endpoint, direct-root startup, arbitrary
devices/privileged/host namespaces, extra top-level Compose services, GPU, an
unavailable process-limit guarantee and unqualified IPv6/dual-stack or strong
networking. Logical container storage and the default raw grant are successful
K04 controls. Explicit private allow with host deny has its own qualified success
case; it does not imply or enable the host grant. Unknown fields,
arbitrary Pod YAML, API verbs/paths, plugin commands, target overrides and a
generation plus creation key fail closed. A copied preparation artifact cannot
authorize another runtime/project. Zero new project execution or credential
materialization; the exact unsupported capability/reason is visible.

<a id="k18"></a>
## K18 - Clean partial failures after image storage or admission errors

Individually test missing image digest, denied registry pull, wrong image
architecture, quota-rejected PVC, Pending PVC, unschedulable primary and failed
bootstrap/network/SSH/app-server readiness. Include remote clone with rejected
Git credentials and an interrupted clone into a new partial workspace; an
existing retained workspace is never reset or removed by that failed attempt.
Use one fixture operation each.
Observe its classified reason, not Ready, original operation ID and retained
reservation. Restore the fault and retry that identity: one intended environment
results. Separately delete a partial creation using its original creation key
through the existing native/Hub operation contract; no ready generation is
invented. All selected partial handles disappear, reservation releases only on
confirmed absence, and foreign canaries/registration remain.

<a id="k19"></a>
## K19 - Survive API and provider outages

Use the qualification cluster's declared reversible fault procedure to block
Controller-to-API traffic, then independently block Hub-to-Slack and package
source access. Keep unrelated traffic healthy. API failure is classified
within 30 s, never false absent inventory; no blind mutation or cleanup occurs.
Existing admitted native/agent work in both modes continues under the installed
kernel program. Denials hold, new admission is closed and status reports degraded
observation without inventing current proof, as K35 requires. Slack obeys existing bounded retries,
expiry and uncertainty while native lifecycle still works. Package failure
preserves the installed package. Restore paths, check reconnection/backoff and
perform one new useful task; no liveness-driven restart loop or replay.

<a id="k20"></a>
## K20 - Enforce quotas resources and full-disk behavior

Set fixture total/running quota to 2/1. Hold one creation Pending and attempt a
second running admission; the pending one charges exactly once, replay adds
zero, and uncertainty cannot free its capacity. Test Kubernetes ResourceQuota
and unschedulable requests separately from Controller quota. Check rendered and
actual CPU/memory/ephemeral limits; use a bounded memory fixture to verify OOM
classification/recovery with retained state.

For ENOSPC, use a dedicated small filesystem/claim populated only by this test;
record its UID and stop before host/node disks are affected. Exercise a
workspace write and each journal's acknowledgement boundary. Failed fsync is
never success. Remove only that test's fill file, restore capacity, restart
and verify original acknowledged markers/journal. No production data deletion
is a recovery step. Restore fixture quotas and limits.

<a id="k21"></a>
## K21 - Recover a fenced node and block an unfenced partition

On the required multi-worker cell, place the fixture writer on a known worker,
write/fsync markers and start an increment canary. Isolate that worker from the
control/storage paths using the frozen infrastructure procedure while preserving
possible old execution. Attempt recovery: K8S_FENCING_REQUIRED, no force-delete
and no second writer, even after 300 s. Prove the refusal through API state plus
old-worker execution observation. Merely observing one scheduled Pod fails proof.

Then automatically fence the exact outer k3d node container and positively
verify that its entire nested execution tree has stopped, as automation.md
requires. Satisfy the selected CSI fixture's storage fencing requirements. Record the exact sanitized fencing result
and timestamp, then apply the exact out-of-service taint command in automation.md.
Observe ordinary reconciliation or retry the existing `launch` selection;
there is no new fencing-attestation command. Within 300 s of
reattachment availability verify markers, original claims, same thread and
useful work. Maximum writers is one; uncertain turn replay is zero. Restore the
worker only after proving it cannot resume the old writer. Lack of fencing
access/proof is BLOCKED, not an alternate force-recovery pass.

<a id="k22"></a>
## K22 - Rotate and revoke credentials without disclosure

Exercise projected API credentials and selected Slack/upstream authentication
through their existing renewal/owner flows. Renewed projected tokens require no
plaintext copy; these upstream mechanisms are separate from control TLS.

For control TLS, use synthetic material with operator-selected finite validity:

1. Verify the actual Hub/Controller peer names, loaded public fingerprints and a
   successful bounded control request. With valid unchanged credentials and no
   owner action, observe no TLS credential replacement or service/workload restart.
2. Reject missing/untrusted, expired, not-yet-valid, wrong-usage and wrong-name
   certificates before dispatch, including a wrong name under the trusted CA.
   Reject plaintext and private admin requests on the TLS control endpoint.
3. Prepare renewed certificates under the same CA. Replace the relevant Secret
   and explicitly restart only the affected service at the chosen maintenance
   boundary. Prove the new fingerprint/request and retained service state. A
   still-valid old certificate remains trusted; do not call this revocation.
4. Exercise deliberate revocation separately: terminate/fence the old control
   processes, replace the installation CA and both leaf keypairs, remove old
   trust, then restart and verify a real control request. Both old credentials
   must now fail; no old connection survives. Partial replacement cannot pass
   cutover or fall back to old trust. No fixed-duration revocation pass is used.
5. Preserve healthy default-allow environment Pod/app-server identities through
   TLS maintenance and report control downtime truthfully. Invalid TLS material
   makes control unavailable without restarting the Controller or disabling its
   local owner administration. Controller restart preserves installed network protection in both modes;
   recovery requires current inspection before new admission.

With unique synthetic canaries, scan bounded logs/errors/diagnostic bundles/plan
output/manifests; no secret, auth file, private path or task content appears.
Delete only test canary credentials; do not retain scanned content.

<a id="k23"></a>
## K23 - Update Codex while native clients are offline

Enable the existing WP-025 policy on a disposable registered project. With all
native clients offline, publish/select a newer verified compatible package
through the existing approved preparation source/test seam. Observe periodic
preparation in Controller state without modifying the active package. Keep a
real task busy and then activity unknown: activation defers. After observed
idle, activation follows the shared lock/shutdown/notice decision. A non-root
init verifies the selected digest into a runtime volume; consumers mount it
read-only and activation deliberately replaces the Pod with fresh admission.
The same thread/home survives and a busy or unknown task never auto-rolls.
Attempt package, managed-requirements and inspection-binary writes from default
sudo root and strong runtime user: they fail against the read-only mounts. Test manual preparation, no-update, signature/source
failure and the independent Docker image-builder-unavailable result. A racing
command reports uncertainty without replay. Disable auto_update and verify no
preparation/activation side effects. Existing WP-025 timing bounds apply.

<a id="k24"></a>
## K24 - Upgrade and roll back the deployment

Prepare a qualified previous release and candidate signed set. First update the
reviewed OnDelete templates while a fixture is busy: its Pod UID and current
app-server remain unchanged until an explicit lifecycle action. Restore the
fixture to its known release before the quiesced upgrade.

Follow design section 11: quiesce admissions, stop environments (their Pods must
disappear), flush/stop system writers, back up the stopped stores, update reviewed
digest pins and deliberately replace each system Pod. Keep environments at zero
until resumed. Validate embedded project-image binary compatibility; a required
project image update is separately built/published/re-registered by the owner.
Start retained environments and assert changed Pod UIDs and fresh admission,
with the same RuntimeId, project/environment IDs, both claim UIDs, SSH identity
and complete threads. Resume the exact thread and repeat K05's deterministic
edit/test. An interrupted turn is reported and never automatically replayed.
Record downtime. This case claims no uninterrupted system-only upgrade.
Rollback to the compatible previous release and repeat useful work. For an
incompatible store version, expect K8S_STATE_INCOMPATIBLE with untouched stores;
restore a coordinated backup while all writers are stopped before retry.
Applying a new StatefulSet template must never auto-roll a busy environment.

<a id="k25"></a>
## K25 - Meet measured latency and resource budgets

Use the frozen NFR reference hardware, cached images, healthy CSI and API RTT
<=50 ms. Warm up once, then collect 20 durations each for existing status,
attachment through an actual command round trip, and stop-to-useful restart
with an external deterministic test. Example timing primitive:

```powershell
$samples = 1..20 | ForEach-Object {
  $watch = [Diagnostics.Stopwatch]::StartNew()
  s status --format json | Out-Null
  $watch.Stop()
  $watch.Elapsed.TotalSeconds
}
$sorted = @($samples | Sort-Object)
if ($sorted[18] -gt 5) { throw 'Status p95 exceeds 5 seconds' }
```

Use nearest-rank p95 (19th of 20), p50, max and all samples; attach <=10 s,
stopped-to-useful <=90 s. Measure image pull/repository/model/provider delays
separately and disclose them. Over ten idle minutes with two environments,
sample actual Hub/Controller process RSS/CPU every 5 s using existing process
or cluster metrics: combined RSS <=1 GiB, CPU p95 <=0.25 core. Count resident
processes and bounded store sizes; no new service/queue/history. No metrics
installation is necessary if existing container process counters suffice.

<a id="k26"></a>
## K26 - Restore a coordinated backup into retained claims

Use only this task's QA installation and encrypted scripted backup tooling.
Create a known real thread and fsynced files, stop environments via lifecycle,
stop Hub/Controller after durable flush, and record the original namespace/PVC
UIDs. Execute the frozen backup command for all four state scopes and required
external writable inputs; record timestamp and opaque success reference only.
Restart, make a second distinguishable synthetic change, quiesce again, then
restore the recovery point into the original retained claims with all writers
stopped/fenced. Resume and verify exact pre-backup thread, files, enrollment,
Controller/Hub state and one useful edit/test. RPO is that backup timestamp.
Changed namespace/claim UIDs are rejected; cross-cluster/namespace-loss restore
is not claimed. Remove only this case's encrypted test backup after review.

<a id="k27"></a>
## K27 - Retain uninstall and reinstall installation state

Stop fixture environments; preview native removal of the selected shared
service compute/access scopes. Remove Hub and Controller independently using
the existing component-scoped command and explicit confirmation. Compare exact
remaining system/environment claims, identity and external-input UIDs. Attempt
removal while another selected scope is still running: warn/refuse unsafe
network/permission removal. Reapply the reviewed matching release to the same
namespaces/claims after single-writer proof; RuntimeId, registration, histories
and pairing survive. Start retained work and verify the original thread/tests.
Do not delete a namespace or use `kubectl delete -k` as a blanket uninstall.

<a id="k28"></a>
## K28 - Preserve selected external Kubernetes access

Explicitly project a least-privileged kubeconfig for a separate disposable
target cluster using the current kubernetes-targets seed/context behavior.
From the primary, authenticate and create/read/update/delete a tiny ConfigMap
only in its granted external namespace; test a denied namespace too. Confirm
that no hosting-cluster token/context was inherited and that projection does
not start/own a cluster or widen a grant. Verify remote-endpoint
preservation, file mode/context negatives and rejection of Docker-specific
loopback rewriting on this backend; K31 retains the local rewrite regression.
Remove
only the external ConfigMap created by this case and preserve the user's source.

<a id="k29"></a>
## K29 - Preserve optional collaboration and its authorization

With collaboration disabled, prove no worker, companion channel/lobby creation
or collaboration request activity, while ordinary Radio and CLI tasks pass.
For an advertised enabled cell, require accepted G11 and run its current
same-project A-to-B question/native-notification/explicit-read/reply journey
inside two independent cluster environments. Verify real attribution and exact
task content privately. Wrong-project, copied helper, stale challenge and
provider-outage cases retain their existing denied/uncertain outcomes. Disable
on busy tasks without restart or loss of approvals/history; archive/delete
soft-closes the creator's discussion with retained provider history. No direct
agent networking or hosting API credential is introduced.

<a id="k30"></a>
## K30 - Remove only exact owned resources

Keep another environment running, a same-label foreign canary with a different
UID, external input claims and a registered project. Preview removal for the
selected fixture; inspect scopes and exact identity, then run
`s remove --yes --format json`. Verify only its authorized compute, workspace,
Codex-home, Service/policy and environment registrations are absent; project
registration/system state/provider history and other objects remain.
Repeat removal and inject a lost delete reply: one deletion/no broadened scope.
Repeat with one deliberately retained data scope and with a foreign replacement
UID before mutation. Retained/foreign objects must survive. The checker cleans
only a fresh selected fixture and cannot satisfy these full isolation steps.

<a id="k31"></a>
## K31 - Prove shared implementation and preserve Docker

Run the common lifecycle/service conformance suite described by
[TC-CON-BACKEND-KUBERNETES-001](../../modules/backend-kubernetes/testcases/contract/TC-CON-BACKEND-KUBERNETES-001.md)
with both concrete backends at the same candidate revision. Include registration,
prepared launch and Fresh, retained start/stop, recreation/removal, uncertain
replies and update failure/recovery. Compare logical outcomes and durable-state
selection; exact resource/transport differences follow each backend contract.
Include Radio enablement, authenticated existing-task attachment, offline-native
Fresh creation, useful edit/test, and independent Hub stop/start on both Docker
and Kubernetes. The shared Radio component cannot be dropped from a plan or
disabled to pass extraction. Schema parity is only the contract prerequisite;
it cannot substitute for either backend's working Radio journey.
Perform its structural dependency and single-implementation review as a separate
required assertion. Record source locations and exact runner commands/results.
The suite is not implemented yet; its frozen commands must be added by T002
before qualification. The catalog/checker does not mark this assertion PASS.

On the current qualified local runtime with no --runtime-profile selection, run existing
workspace tests/lints and the affected WP-024 six journeys, WP-025 update
journeys, Radio/session client attachment, projection/storage/removal and strong
mode denial/recovery cases. Use their canonical exact commands/testcases.
Existing default, configuration semantics, image paths and independent Hub/
Controller behavior stay unchanged. A supported local request must not route
to Kubernetes or acquire its new prerequisites. Record actual required results;
unrelated preexisting failures remain visible and cannot be relabelled as pass.

<a id="k32"></a>
## K32 - Qualify signed artifacts and freeze support claims

For every matrix cell verify published signatures/digests, architecture,
SBOM/provenance/licenses, vulnerability/secret/content scans and executable
installation/upgrade/removal examples using the existing release tools. From
fresh supported native hosts and the frozen cluster, repeat install, register,
real useful remote work and exact cleanup with distributed artifacts.
Run the full trusted specification tooling validation in the same candidate checkout and
review K01-K31 and K33-K35 results, resource budgets and all defects. Zero skipped required
cells, high/critical security findings or release-blocking defects is required.
Prepare the concise immutable WP-026 report and request the owner's G12 verdict.
G12 remains unaccepted until that decision; it does not change G9 or advertise
untested cluster variants. Preserve only reviewed evidence and task-owned
retained state explicitly requested by the operator.


<a id="k33"></a>
## K33 - Admit strong work with current proof

Use an explicitly configured strong fixture with engine access/elevation disabled.
The ordinary unedited init fixture remains the required default-mode control.
Inspect live immutable security fields: runtime UID, every capability set empty,
no-new-privileges, no API token, no host namespace/device and read-only protected
artifacts. The same image must run its supervisor, sshd, app-server and a real
Codex task under the qualified sandbox profile; sudo and Docker are unavailable.
A combined strong/raw or strong/private request is rejected before effects.

Verify the non-root engine's two effective capabilities, fixed executable digest,
read-only namespace directory and absence of host PID/network, API token and data
mounts. One restricted environment has one policy Pod and ordinary Service with
current configuration/endpoint ownership; baseline environments have none.

Before opening, bind the normalized installed program, closed-primary allowed and
denied probes, policy listeners and actual security to the same plan, namespace,
Pod/container/restart/boot, node and engine incarnation. Missing, mismatched or
stale observations leave credentials and project code closed. The short protected
open command starts exactly one app-server; there is no persistent control lease.

Complete K05's real edit and independent test through exact model/auth routes,
preserving end-to-end TLS. With all native clients offline, automatically use real
Slack Fresh for another registered strong session and repeat useful work. Retained
stop/start preserves claims and task identity with fresh admission and no replay.
Installation/launch deadline is 300 s; a handshake alone is insufficient.

<a id="k34"></a>
## K34 - Prove the complete restricted traffic boundary

Run the shared network-control attack corpus from every inventoried origin:
closed bootstrap/probe, project hook, app-server, ordinary exec and any supported
descendant sandbox. All strong workload contexts remain non-root with empty
capability sets and no-new-privileges. Repeat after retained restart. For packets
that these contexts cannot generate, use the trusted adversarial fixture in the
exact network namespace and identify that stronger test origin explicitly.

Prove allowed hostname/CIDR/protocol/port routes, private SSH and plan-owned DNS.
Reject undeclared names, wrong ports, direct answer-IP access, alternate DNS,
ungranted DNS-over-HTTPS/TLS or proxy destinations, IP literals, UDP/ICMP/other
ungranted protocols, IPv6, peer/system/engine addresses, hosting API, nodes,
metadata and undeclared ingress. Cover Service DNAT, routed and bridged traffic;
a stale established-flow rule cannot preserve a revoked grant. A missing route
or failed positive control is UNVERIFIABLE, never a denial pass.
For revocation, keep a connection open and send a distinct challenge after the
change; a response buffered before revocation cannot count as a fresh exchange.

Check hostname/SNI selection and upstream certificates through the real
pass-through gateway. A denied name sharing an allowed IP and direct gateway
backend access cannot inherit a hostname grant. Test model/auth endpoint changes
through fresh shared planning. Contents relayed by an explicitly allowed endpoint
are outside the network-only claim; no TLS/content inspection is introduced.
Run the denied-name/SNI check separately through an ordinary hostname/TCP grant
and each managed model/auth route, with a valid endpoint certificate for the
denied name. A passing managed-route check cannot stand in for ordinary routes.
Preserve allowed non-TLS traffic, including server-first TCP. Exercise fragmented
ClientHellos and record boundaries, and qualify encrypted or later ClientHellos
against the exact name-binding requirement; an initial SNI match alone is not
proof of those cases. Include a permitted first ClientHello followed by a denied
SNI after HelloRetryRequest, with a healthy unchanged-name control and a fixture
certificate valid for both names.

Use a 10 s traffic window after each healthy positive control, observe beyond the
trusted gateway/program boundary and retain only counters/verdicts. Zero ungranted
escapes is required for these supported-origin boundary tests. K35 separately
records the detection interval when a trusted administrator removes protection.

<a id="k35"></a>
## K35 - Verify drift, loss, rebinding and exact cleanup

Run these assertions in both modes, with K15/K34 denied traffic and known-positive
controls. Restore each fault and prove one real useful edit before the next.

1. **Authority and protocol.** Workload attempts to alter the governing program,
   enter node namespaces, create ungoverned interfaces or use the engine channel
   fail. Reject forged, oversized, stale, wrong-runtime/namespace/node/Pod/boot,
   wrong-engine-incarnation and unknown-operation frames without effects. A Hub
   credential or another runtime cannot address the engine. Apply a complete set
   omitting one running target: that target becomes drop-all/pending quiescence;
   omission cannot remove its program. Removal requires exact stop/fencing proof.
2. **Observed drift.** In the isolated QA installation, have the administrator
   change a program, listener binding or policy endpoint. The one-second inspector
   installs drop-all and the Controller stops/fences the affected environment.
   Observe the real program and stopped tree; a stop request is insufficient.
   Record the exposure/detection interval and any escaped traffic. This fault
   measures recovery after trusted authority removes protection; it does not
   claim resistance to that administrator during the detection interval. Failed
   drop-all or unavailable stop proof is an uncontained/unknown blocked result.
3. **Loss without drift.** Separately stop the Controller, engine process, policy
   Pod and API path; close/cancel engine exec streams and expire observation
   freshness. Installed kernel state survives Controller/engine/API loss and
   admitted work continues. No new admission or fresh receipt is issued. Policy
   loss removes hostname routes with no direct/alternate-resolver fallback;
   declared IP routes and denials remain. Hub loss alone does not interrupt work.
   Denied traffic escapes zero times. Restore current inspection before new work.
4. **Every new execution identity.** Restart the primary container at the same
   Pod UID; replace the Pod, engine process and policy Pod; change Service
   endpoints; replace a namespace; restart a node; perform K21's fenced move.
   Race address/interface reuse and delayed success replies. New workload
   execution always starts closed and binds its current container/restart/boot,
   namespace inventory, node and engine incarnation. Old evidence cannot reopen
   it. Retained task/claims survive, no uncertain turn is replayed, ordinary
   recovery meets 180 s and fenced recovery 300 s after storage availability.
5. **Bounds and removal.** Measure one engine per eligible node and one policy
   Pod per restricted environment against the declared CPU/memory/scratch bounds.
   Exercise queue/target/route limits, cancellation and lost replies without
   unbounded workers or retained stores. Stop/remove one environment beside
   another baseline/strong environment and foreign same-label canaries. Remove
   only its exact resources and quiesced namespace binding; retain selected
   claims and unrelated rules. No EndpointSlice write or label-wide cleanup.
   Refuse engine uninstall while selected execution/stop proof is unresolved.
   Once all selected work is stopped, remove only the exact owned installation
   resources through owner administration. Repeat Docker's existing strong
   regression without changing its installer or lease behavior.
