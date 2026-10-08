# WP-026 executable acceptance procedures

These procedures define the required observable behavior of the future
implementation. `acceptance.py check` executes now without a cluster. Product
commands using `--runtime`, `--registered-project` and `ssh-proxy` are the target
CLI contract defined by this package and must be implemented before live runs.
No product command or Kubernetes test has been executed by authoring this file.

`scenarios.json` is the ordered required catalog and TESTCASE mapping. Run all
K01-K38; run the command subchecks plus every assertion of their full case.
All actions run automatically, including actions through real clients and
owner administration. Follow [the local k3d automation contract](automation.md).
A missing automated path is BLOCKED, never a manual fallback or a substituted
client result.

## Fixtures, commands and verdicts

Freeze exact candidate commit, signed image digests, Codex/client versions,
Kubernetes patches on minors 1.35 and 1.36, CNI/CSI versions, StorageClass,
cluster network facts, node/runtime/kernel and fencing/backup commands before
testing. Run all cases on both amd64 minor boundaries and on arm64 at the
primary minor. Windows and macOS CLI/Desktop/VS Code clients run K08-K10 on the
primary cell. Real Slack and phone are required. The same local k3d cluster has one server and two agent containers and runs
both K21 branches; recreate it sequentially for the frozen version/architecture
cells. There is no VM reference environment. Single-node smoke results cannot
qualify K21.

Use dedicated namespaces named `spacesuit-qa-system`,
`spacesuit-qa-workloads` and, for strong mode, `spacesuit-qa-guards`, or a
`spacesuit-qa-` prefixed variant, and a new RuntimeId. The QA storage fixture
has its own infrastructure namespace, outside product Controller authority. Before each destructive case, compare the exact namespace and
object UIDs with the private fixture inventory. Do not use a production cluster
or a shared namespace. Record preexisting/foreign canary identities; never
clean up by label selection alone. Ordinary fixtures use two projects and at
most three environments; fault cases reduce quota/volume sizes instead of
creating a large workload.

Owner-provisioned prerequisites: CSI with RWOP and tested fsync/rename/locking;
enforcing CNI; trusted registry/pull access; exact-namespace-get RBAC; owner
Kubernetes access; private control TLS Secrets; current Codex and Slack
credentials held only in their approved stores. Fixtures use synthetic secrets
for disclosure tests. Keep real values, profile/kubeconfig files, private paths,
raw output, screenshots containing content and transcripts out of reports.

Initialize a project using the candidate's existing `spacesuit init` and
publish its Compose-selected primary image through the existing owner build
workflow. The image must contain the current Spacesuit/bootstrap binaries,
official supported Codex, SSH, Git and Python 3 for the tiny test application.
Python belongs to this test project, not the Spacesuit product runtime. Set
these public configuration fields in its generated `.devcontainer/spacesuit.yaml`:

```yaml
schema_version: '1'
project:
  name: wp026-fixture
workspace:
  mode: local-only
storage:
  workspace: volume
  codex_home: volume
container:
  engine:
    host: deny
network:
  mode: default-allow
agents:
  codex:
    auto_update: false
```

Keep required generated image/tool fields. Do not copy the generated local
raw-engine/container-storage defaults into a Kubernetes fixture. For K23,
explicitly enable the existing update setting. For live inputs, use only the
private cluster-PVC bindings defined in the IFC. Profile examples are synthetic;
replace namespace UIDs and local paths with actual verified values privately.

Set the following shell inputs to the installed candidate, private profile,
initialized fixture and reviewed Kustomize overlay. These are test inputs,
not product environment-variable requirements:

```powershell
$ErrorActionPreference = 'Stop'
$Spacesuit = $env:SPACESUIT_QA_BINARY
$Profile = $env:SPACESUIT_QA_PROFILE
$Project = $env:SPACESUIT_QA_PROJECT
$Overlay = $env:SPACESUIT_QA_OVERLAY
foreach ($value in @($Spacesuit, $Profile, $Project, $Overlay)) {
  if ([string]::IsNullOrWhiteSpace($value)) { throw 'Missing explicit QA input' }
}
$Target = Get-Content -LiteralPath $Profile -Raw | ConvertFrom-Json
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
  & $Spacesuit --runtime $Profile $verb $selector $ProjectId `
    --session $Session @tail
  if ($LASTEXITCODE -ne 0) { throw 'Product command failed; inspect privately' }
}
foreach ($ns in @($Target.systemNamespace, $Target.workloadNamespace)) {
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

   Confirm two system StatefulSets only when Radio is enabled, replicas 1,
   OnDelete, separate RWOP claims, exact RBAC and no public Service/Ingress.
2. Apply `k apply -k $Overlay`. Wait for the exact Controller/Hub Pods to become
   Ready, then run `& $Spacesuit --runtime $Profile doctor inspect --format json`.
3. From an owner client, inspect empty runtime inventory through the existing
   list/status path. Establish private admin and authenticated Hub control.
   Verify no environment Pod/claim exists yet and no workstation daemon runs.
4. PASS: both logical services honor their contracts in <=300 s with pinned
   imageIDs, correct state mounts, own-only credentials and no extra process.
   Pod readiness alone is insufficient. Retain installation for subsequent cases.

<a id="k02"></a>
## K02 - Reject an invalid target or prerequisite

For each independent input below, copy the private QA profile/overlay, change
only that input, run doctor and attempt register/launch, then discard the copy:
wrong context/RuntimeId, replaced namespace UID, omitted namespace UID,
unsupported version/IP family, missing RBAC, unavailable RWOP CSI, non-enforcing
CNI, wrong architecture/signature and expired API credential. Keep a known
working control target to distinguish outage from denial.

PASS: the applicable interface reason code appears before project execution or
credential materialization. Target/schema/permission failures have zero workload
effects. Active capability failures may leave only the exact journaled,
credential-free admission fixture, which must be cleaned up by owned identity.
`doctor inspect` performs no mutation and cannot prove CNI enforcement or CSI
semantics from a class/plugin name. Actual capability proof belongs to launch
admission and K14-K16/K21 qualification. Unknown capability remains BLOCKED.

Also recreate the disposable system namespace under the same name while retaining
the old fixture configuration and Controller state. With every native client
offline, attempt the background Slack lifecycle path. Controller startup/admission
must report K8S_TARGET_MISMATCH before effects because the system UID changed.
Repeat with the workload namespace and with a denied/unavailable Namespace GET;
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
## K04 - Register a project without compute

```powershell
& $Spacesuit --runtime $Profile project register --project $Project --format json
if ($LASTEXITCODE -ne 0) { throw 'Registration failed' }
k -n $Work get pods,statefulsets,pvc,services
```

PASS: registration resolves the Compose-selected published digest, captures
only selected private inputs and enrolls the project with the existing Hub;
no environment compute/claims or builds occur. Repeat the same registration
and verify one current definition. Updating inputs preserves existing running
work. A second client lists/selects the ID without the original checkout.
`acceptance.py run` automates only the no-compute command subcheck.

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
Close tunnels and reconnect: no resource leak or lifecycle mutation. Repeat the
native portions on Windows and macOS. Retain no pairing code in evidence.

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
work continues during Hub loss; healthy default-allow direct attachments continue during
Controller loss; strong work stops under K36; new lifecycle reports unavailable. Recover <=180 s and prove a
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
From the primary (including qualified UID-0 cell) and Hub, attempt token-file
reads, runtime API mutations, system-state reads and forbidden mounts. All fail.
As the Controller account, test the exact RBAC allowlist with administrator
impersonation only in the test client: no system-namespace content reads, Secret read,
RBAC write, namespace list, nodes/proxy, token issuance, ephemeral-container
injection or wildcard effect. Exact GET of both configured Namespace objects
succeeds; GET of an unrelated Namespace and namespace list/watch/mutation fail.
The two allowed objects include metadata/status, not their namespaced contents. Verify
actual API denial, not only `auth can-i`; create permission's namespace-wide
indirect mount authority is the documented trust boundary.

<a id="k15"></a>
## K15 - Enforce network and peer isolation

Run two environments from distinct projects and one same-project independent
environment. From each primary and the UID-0 fixture, attempt connections to
peer SSH/control, system admin/control and configured metadata endpoints over
every enabled IP family. Use bounded actual requests and a reachable permitted
control endpoint. Forbidden connections fail. Also attempt actual ungranted
authenticated cluster/node management operations: all must fail. Reachable
unauthenticated API discovery is not a credential grant or a denial-test pass;
Hub's authenticated exact SSH session and normal permitted Internet work pass.
Remove/break required fixture policy through owner administration during a new
admission: project hooks and credential release remain blocked. Also repeat
against already-running work with continuous bounded denied requests and a
reachable allowed control. Separately add an allow policy, change a selected
identity/selector and change a required endpoint. Verify effective-state drift
detection and the shared quiesce/stop result; record escaped packets as failures,
never as successful containment because stop was requested. Restore the exact
plan and prove recovery only after fresh verification.

Interrupt API/watch observation without changing healthy enforcement: already
admitted baseline work continues, new admission stays closed, and stale facts
are not reported as freshly verified. Freeze exact probe endpoints, deadlines,
output observations and rule mappings before T001 completion; this expanded
intent is not an executable replacement for that outstanding matrix.

Strong network mode (Q10) is a required part of this case on every cell that
advertises it. Launch a default-deny environment with one declared hostname
route, one declared CIDR route and the Hub session, then perform the real edit
and test. From the primary, the controlled UID-0 cell and every exec context,
prove with bounded actual requests that:

- the declared name and the declared CIDR are reachable on their exact ports,
  and upstream TLS is not terminated;
- an undeclared name, the same name on another port, a direct connection to
  the declared name's resolved address, an alternate resolver, IPv6, ICMP and
  another IP protocol, peer and system addresses, the Kubernetes API, node and
  metadata addresses all fail;
- no attempt to change either guard, its routes or the Pod's DNS succeeds.

Keep bounded denied traffic running and, one at a time, delete or broaden the
owned NetworkPolicy, delete the policy Pod, stop the Controller, restart the
primary container and delete the Pod. Record any escaped packet as a failed
boundary assertion. Denial must hold throughout, execution must stop within
the lease when required health is lost, and work may resume only after fresh
admission on current evidence. Verify both guard receipts and image
identities, and that the Pod guard's init container held only `NET_ADMIN`, no
token and no claim.

Prove that the node guard holds by itself. In a controlled cell, inject
`NET_ADMIN` into the Pod and remove the Pod guard's rules: every denied path
stays denied, and the node guard reports the change and expires the lease.
Stop the node guard process: its rules stay in the node kernel, denial holds
and the lease expires. Create a strong Pod before its program exists and on a
node outside the strong pool: the first passes no traffic and the second is
not admitted. Confirm that the node guard holds no project data, claim or
workload credential.
A cell that does not advertise strong mode rejects default-deny before
credential delivery. Plain policy installation, polling or a later stop cannot
supply this proof.

<a id="k16"></a>
## K16 - Honor copy live RO RW and auth inputs

For each row create a dedicated tiny synthetic source, register its exact private
binding, launch, perform the action, then verify both source and destination:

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
unsafe target, incompatible access mode and laptop live path. All fail before
credentials/project code. Remove environment resources; external source claims
and unselected siblings remain. Use synthetic values except the bounded real
upstream auth check; retain only outcome booleans.

<a id="k17"></a>
## K17 - Reject unsupported capabilities and malformed authority

Run schema examples with `acceptance.py check`, then replay corresponding bad
documents at actual preparation/provider entry points. Also select container
storage, raw/private Docker engine, privileged/host namespaces/devices, extra
Compose containers, GPU, process-limit capability the cluster cannot enforce,
IPv6/dual-stack baseline and default-deny on a cell not qualified for strong
mode. Unknown fields,
arbitrary Pod YAML, API verbs/paths, plugin commands, target overrides and a
generation plus creation key fail closed. A copied preparation artifact cannot
authorize another runtime/project. Zero new project execution or credential
materialization; the exact unsupported capability/reason is visible.

<a id="k18"></a>
## K18 - Clean partial failures after image storage or admission errors

Individually test missing image digest, denied registry pull, wrong image
architecture, quota-rejected PVC, Pending PVC, unschedulable primary and failed
bootstrap/network/SSH/app-server readiness. Use one fixture operation each.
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
Existing default-allow native/agent work continues. Strong work expires its
lease and stops under K36, with denial held throughout. Slack obeys existing bounded retries,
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
and timestamp. Proceed with ordinary controlled replacement; within 300 s of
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
   local owner administration. Controller restarts in a strong cell must
   meet its existing fail-closed lease; uninterrupted strong work is not assumed.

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
idle, activation follows the existing lock/shutdown/notice contract and the
same thread/home survives. Test manual preparation, no-update, signature/source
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
Perform its structural dependency and single-implementation review as a separate
required assertion. Record source locations and exact runner commands/results.
The suite is not implemented yet; its frozen commands must be added by T002
before qualification. The catalog/checker does not mark this assertion PASS.

On the current qualified local runtime with no --runtime profile, run existing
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
review K01-K31 and K33-K38 results, resource budgets and all defects. Zero skipped required
cells, high/critical security findings or release-blocking defects is required.
Prepare the concise immutable WP-026 report and request the owner's G12 verdict.
G12 remains unaccepted until that decision; it does not change G9 or advertise
untested cluster variants. Preserve only reviewed evidence and task-owned
retained state explicitly requested by the operator.


<a id="k33"></a>
## K33 - Admit the exact strong topology before useful work

Automatically install the strong overlay on the local k3d cell. Verify the
bound guard namespace, both dedicated worker identities and guard imageIDs,
exact RBAC, host/PID/namespace authority, no guard credential or data PVC, one
policy Pod/Service per environment and no policy Pod for default-allow. Check
the init guard exits before the primary gate can open. Attempt a strong Pod
on an unprepared or foreign node and while each required receipt is absent,
stale or for another boot: K8S_ADMISSION_FAILED or
K8S_UNSUPPORTED_CAPABILITY, zero selected credentials or project hooks released.
Only credential-free trusted bootstrap/probes may exist before admission.

On the qualified node, bind both guard receipts, listener bindings, effective
policy and allowed/denied probes to the same plan, Pod/container, node boot,
network namespace and supervisor nonce. Open the existing three-second lease.
Run K05's real code edit and external test through the allowed active model
and authentication routes. Assert exactly one app-server via the trusted
process inspection and one managed session, retained original claims, and
end-to-end upstream TLS with no injected trust anchor. Deadline 300 s; a
handshake or API object alone never passes. With all native clients/workers offline, automatically invoke real Slack Fresh
for another registered strong session and perform the same edit/test. Retained
stop/start/restart use the existing runtime path, require fresh guard proof,
and preserve exact state without a native claim or prompt replay. Stop both
fixtures normally.

<a id="k34"></a>
## K34 - Prove the complete strong traffic boundary

Use the shared network-control attack corpus from every inventoried origin,
including pre-admission bootstrap/probe, project hook, app-server, ordinary
exec and supported UID-0 exec. All actual workload contexts have zero
capabilities and no_new_privs. Repeat after retained restart. For raw/socket
cases that the workload cannot generate, use the existing trusted adversarial
fixture in the exact network namespace and record that stronger origin.

Keep an independent reachable allowed control. Assert declared exact DNS/TCP/
UDP routes, explicit IP/CIDR routes and selected private SSH ingress work.
Assert zero externally observed ungranted packets for direct resolved-IP,
wrong/missing SNI, alternative DNS/DoH/DoT, redirects, proxy/VPN, fragments,
IPv6 extension headers, all other IP protocols, source/ARP/NDP spoofing,
multicast/broadcast, metadata, node/runtime/API endpoints, same-node and
cross-node peers, product loopback endpoints and undeclared ingress. Include
Service DNAT, bridged and routed paths; no default conntrack-established rule
may preserve a revoked grant. IPv6 stays entirely denied on the IPv4 cell.
No-route or failed positive control is UNVERIFIABLE, not a denial pass.

Observe ungranted traffic beyond the trusted guard/gateway boundary; bytes
sent to the trusted gateway for its SNI check are not an upstream grant.
Alternative encrypted DNS/proxy tests use ungranted destinations. Contents
relayed by an explicitly allowed destination remain outside the shared
network-only claim; no TLS inspection or content-control claim is introduced.

For hostname grants compare the exact destination/SNI and upstream certificate
through the real pass-through gateway. A denied name sharing an allowed IP,
an IP literal and a raw connection to the gateway's backend must not gain the
hostname grant. Test active model/auth endpoint changes through fresh shared
planning; no provider-wide wildcard is created. Run each fault traffic window
for 10 s after an observed healthy control, then restore and verify useful
work. Retain counters/verdicts, never packet payloads or captures.

<a id="k35"></a>
## K35 - Test each guard independently and reject authority tampering

First attempt ruleset changes, namespace entry, extra interfaces, raw sockets,
host/PID/device/runtime-socket access and guard-channel use from each admitted
workload context. Assert actual denial and unchanged normalized guard digests.
Attempt forged, oversized, stale, wrong-node/Pod/boot/namespace requests and
unknown operations on the private guard channel: closed rejection, no effect.
A second runtime or a Hub credential cannot address the guard.

Using only the isolated QA administrator, remove the Pod guard while bounded
adversarial traffic runs; the node guard must independently maintain every
K34 denial. Restore it behind closed admission, then remove the node's
per-environment program while preserving its catch-all floor; the Pod guard
and node floor must retain denial. Separately remove the node enforcement
point entirely to prove the Pod guard's independent boundary. This deliberate
administrator fault is not a claim to resist a malicious node administrator.
Each observed change closes the lease/admission, yields failed current
verification and requires a new epoch. Zero escaped ungranted packets is
mandatory; a later stop cannot erase a leak.

Delete/broaden the outer NetworkPolicy, change labels/selectors and substitute
a foreign policy endpoint. Both guards retain their declared route limits;
no redirected Service or reused address may turn a hostname grant into an
arbitrary destination grant. Test known-positive traffic outside the affected
fixture concurrently. Restore only exact owned objects; retain no injected
capability in a supported primary.

<a id="k36"></a>
## K36 - Fail closed on health loss and uncertain control

Independently stop the Controller, node guard and policy resolver/gateway;
close API exec/attach streams; stall guard inspection; expire observation
freshness; and partition control without stopping old execution. Exercise
EOF, malformed/oversized lease data, replayed sequence/nonce and clock rollback.
Run K34's denied traffic before, during and after each fault. Both kernel
guards keep their default-drop floor independently of process/watch liveness.
An unavailable policy service never selects an alternate resolver/direct route.

Assert no new credential release, exec, attach or user input after health is
invalidated; the last valid three-second supervisor lease expires using a
monotonic clock. Verify the old process tree is stopped through the external
node observer; unavailable proof is critical-uncontained/BLOCKED, not success.
No new writer is started while old execution is uncertain. Denied traffic
escapes zero times. Restore health and perform fresh binding/admission before
one new useful edit; do not replay the interrupted turn. Ordinary Hub loss
alone leaves a healthy Controller/guard/policy lease valid. Default-allow
K19 behavior remains independent of this strong-mode lease.

<a id="k37"></a>
## K37 - Rebind every restart and prevent stale admission

Automatically exercise primary-container restart with the same Pod UID,
Pod replacement, node-guard process restart, policy Pod replacement, Service
endpoint change, namespace replacement, node restart and K21's fenced move.
Race interface/index/IP reuse and a Pod appearing while the guard restarts.
Existing namespace/init status is never current-container admission proof.
The node's catch-all floor denies every unmapped Pod interface, including
same-node bridge and node-local paths, before any per-Pod allow is installed.

Compare node UID/boot, Pod UID, container ID, network namespace identity,
interface inventory, supervisor nonce, guard/policy-service incarnations and
plan digests. Any relevant change invalidates the old receipt/lease. A delayed
success response from the old instance cannot reopen the new one. Reinspect
both real guards and policy-service identity, rerun probes and issue a fresh
lease only to the current boot. Same durable environment/thread/claim
identities survive; compute identity changes where specified. Confirm zero
automatic turn replay and useful same-thread work within 180 s for ordinary
recovery or 300 s after positive fencing/storage availability.

<a id="k38"></a>
## K38 - Bound and remove strong resources without collateral effects

Measure the declared node-guard and per-environment policy-service resource
budgets in addition to K25's existing services; count one guard per strong
node, one policy Pod per strong environment and no extra persistent store.
Stress bounded request queues, watchers, stream cancellation and route limits.
Overload must reject/defer new work and fail closed when health goes stale,
without unbounded memory, worker growth or evidence capture.

Stop/remove one strong environment while another, a default-allow environment
and a foreign same-label canary remain. Remove only its UID-bound policy
Pod/Service/EndpointSlice/policy and kernel mapping; retain selected claims.
Inject lost create/delete replies and partial startup failure. The journal
reconciles the same handles; no orphan allow rule, duplicate policy Pod or
broad cleanup is permitted. Guard uninstall is refused while any selected
strong execution or its stop proof is unresolved. After all are positively
stopped, remove only task-owned guard rules and installation resources under
explicit owner administration. Keep the node denied/unschedulable until the
administrator deliberately releases the dedicated pool. Compare foreign
rules, claims and identities before/after. Rerun the existing Docker strong
regression unchanged.
