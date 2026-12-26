# WP-022 redesign qualification

## Current notification and lifecycle screen

The 2026-10-04 implementation request selects a private companion channel per
project, one discovery lobby and separate peer discussion threads. Slack Lists
are deferred to [issue #173](https://github.com/spacesuitdev/spacesuit/issues/173).
The selected notification is stock app-server `turn/start` with empty input and
toolOutput. Before contract closure, exercise idle/active/approval-waiting input
and authoritative archive/delete events in a disposable local fixture.

This screen adds at most one 300-line standard-library Python probe, one
temporary container with the existing 64 MiB tmpfs and cached stock Codex,
at most three native tasks and six synthetic turns. It uses a loopback fixture
inside a network-disabled container, no real model/provider calls, no new
production dependency and no retained schema/transcript corpus. Delete the
owned probe after recording its digest and concise outcomes below. Cross-client
presentation and useful installed exchanges remain product acceptance work.

The final 155-line probe had SHA-256
`af9490f7786e4d2bed51ed93007f2f52c3d31e8f18192dbaca33aea003e74625`.
It used the same stock Codex/cache/image tuple documented below, two persisted
synthetic tasks, four turns and six loopback model requests. The final run
exited zero; no real model, provider, credential or external network was used.
Temporary state was removed with the container. The owned probe was removed
after recording this digest; only these concise results are retained.

| Primitive | Observed result |
| --- | --- |
| Idle tool-output notification | functionCallOutput item in events and persisted history, model-visible output, no userMessage item. |
| Active task | Input accepted on the same turn and observed as tool output. |
| Pending native approval | Input accepted on the same turn; the pending request was not resolved until the fixture explicitly declined it. |
| Task archive/unarchive/delete | Exact thread/archived, thread/unarchived and thread/deleted events observed. |
| Archived task recovery | Positive entry in the archived catalog; thread/read succeeds although status is notLoaded. |
| Unloaded existing task | Read still succeeds after unarchive; notLoaded cannot mean deleted. |
| Deleted task | Absent from both complete successful catalogs; exact thread/read returns code -32600 with the qualified thread-not-loaded error. This error alone is not proof of deletion. |

The screen command used the existing invocation below with the owned
notification probe as `$Probe`. Repairs added the unloaded/deleted positive
controls; each run remained within the same disposable limits. The test proves
native primitives, not cross-client rendering, installed notification routing,
durable retirement reconciliation or a useful real-model exchange. Those remain
the direct implementation acceptance cases.

The final amended schemas passed Draft202012Validator definition/reference
checks and 33 positive/negative record cases. Maximum tested eight-agent
discovery metadata was 1911 bytes; an eight-address discussion with maximum
creator-locator fields was 1267 bytes, both below 2048. Focused schema, tasks,
traces, coverage, interfaces, clarifications and work-package checks passed
against the recorded main base. The first interface check used the stale local
main reference; rerunning with the explicit recorded base passed without
changing interface versions or enforcement.

Trusted full validation of this final amendment passed on 2026-10-04: exit 0,
341848 ms, anchor generation 1, enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.
Source was `12a176a0b596b51b2b887b8b4629b660175d6648` plus these canonical
amendments, with base `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`.
The first full run failed because the package's MODIFIED inventory omitted
explicit affected IDs; completing that inventory fixed the front-door check.
No enforcement or product requirement was weakened. The passing command was:

```powershell
$env:GITHUB_BASE_REF = $Base
& $Python -X utf8 -I -B $TrustedBootstrap --repo-root $Repo --git-executable $Git --base-commit $Base --head-commit $Head
```

`$Python` is the existing native Python 3.13 virtual environment; `$Git` is the
physical Git executable, and `$TrustedBootstrap` is the unchanged external copy
extracted from the base commit. The bootstrap verified its own bytes and the
enforcement tree before and after the run. T001 is complete; T002 implementation
may now proceed. The status record itself followed validation. Runtime behavior
and G11 are not qualified by this pass.

## Workspace-local manifest validation (2026-10-04)

The owner supplied Chrome access and directed work to continue. The actual
installed app's manifest editor rejects top-level `metadata_events` with both
manifest major versions 1 and 2, and rejects `metadata.event_subscriptions`.
The documented `events` form and custom `types` are recognized but require
`settings.org_deploy_enabled` to be true. The supplied workspace-local example,
without those declarations, has zero editor errors and an enabled Save Changes
control. The original installed manifest was restored without saving any change;
its existing seven scopes, three event subscriptions and workspace-only
deployment remain in place.

These actual results resolve the contradictory registration forms in the
[manifest reference](https://docs.slack.dev/reference/app-manifest/#events),
[metadata guide](https://docs.slack.dev/messaging/message-metadata/) and
[schema-design example](https://docs.slack.dev/messaging/message-metadata/designing-metadata-event-schema/)
for this qualified app class. The shipping example omits unsupported schema
registration, as the contract permits where registration is unsupported.
Spacesuit continues to validate every closed versioned record from the provider.
No organization deployment or additional permission was introduced.

The installed v3 implementation confirmed a lobby, discovery queries and replies,
a nonempty response containing five native agents, a discussion with its exact
creator locator, and a peer reply. The initiating task read the retained reply
and used it in its original calculation. Both directions received native
functionCallOutput notifications without additional userMessage items. The
owner's Chrome view showed the same question and answer. These are current
product observations, separate from the earlier small-payload primitive screen.
The existing report records the other installed case results and limitations.

Earlier read-only `apps.manifest.validate` attempts with the app and bot tokens
returned `not_allowed_token_type`. That API requires a configuration token, as
its [method reference](https://docs.slack.dev/reference/methods/apps.manifest.validate/)
states; the actual editor provided validation using the owner's existing session.

## Previous candidate qualification

Date: 2026-10-03 (local). Preparation source:
`12a176a0b596b51b2b887b8b4629b660175d6648`, with the canonical amendments in this
checkout; main base `eb2369396d4a1d317dc8eeda8a7cd93d30f877da`.
The owner requested completion of pre-implementation steps after selecting one
Hub, one Slack app, provider-owned history and automatic discovery responses.

## Scope and retained footprint

This is mechanism qualification, not a replacement production implementation.
Use the existing owned provider fixture and stock upstream surfaces first.
The one disposable stdlib Python probe is 299 authored lines. Each isolated run
uses one temporary container, at most three threads/six deterministic turns,
a cached stock executable, no external network, no real model/provider calls,
and a 64 MiB tmpfs. The final run used two tasks and five synthetic turns.
Probe repair/negative runs remained disposable; the final source digest is
`3b99e31f84b5bbbd8a3fa47736d8678d3636f5acab20be3e80efb19ae5eed19a`.
Only this concise record is retained as qualification evidence; no raw transcript
or generated schema corpus is authored evidence.

Stock Codex: 0.160.0, Linux x86-64 binary SHA-256
`12eb3e81114588aca3b7998f4f19e8997b056aca08e57a7ca7c8a3ec8c652aad`.
Generated schema tree: 314 JSON files, 3,540,819 bytes, SHA-256
`639146fbc3eb36ade9eed468f13064d57a9b62e01229568076174f6ee290d52e`.
Tree hashing concatenates sorted relative POSIX path, NUL, file bytes, NUL.
Generated files and temporary Codex state disappeared with the container.

Cached fixture image:
`python@sha256:ab62bdaec8f090e565b8c76a8cac990229c28a42725f356cc32d9f4dea29806d`,
selected as linux/arm64 under Docker. The emulated Python harness gives
functional x86-64 evidence, not native ARM, resource or installed qualification.

## Provider qualification

Calls used the existing private-channel app/credential without printing content
or identities or changing grants. The live grant header matched seven scopes.
`conversations.info` confirmed the owned channel was private, non-shared and
not archived. `conversations.history` and `conversations.replies` with
`include_all_metadata=true` succeeded.

Two inert posts within the previously authorized fixture budget exercised
`chat.postMessage`: a discovery-like root and a correlated response with an
unknown model. Subsequent real thread reads preserved both structured metadata
objects and confirmed native app authorship. These prove the required provider
primitive, not the replacement v3 schema or a useful agent exchange. No new
provider write followed them.

A read-only pagination check selected a retained root, requested
`conversations.replies(limit=1)`, followed `next_cursor` and proved distinct
nonempty reply sets after removing the repeated parent. All three calls succeeded.

This internal customer-built/workspace-local class is qualified. Other history
rate tiers are not; the adapter must respect actual 429/retry-after.
[Thread reads](https://docs.slack.dev/reference/methods/conversations.replies/),
[history](https://docs.slack.dev/reference/methods/conversations.history/).

Current Slack documentation requires custom metadata schema registration in
`metadata.event_subscriptions`; Web API inclusion differs from Events API
metadata subscriptions and their additional read scope. The existing fixture
accepted/preserved the small custom payload without a manifest change.
T002 must declare/validate the actual v3 payload and surface dropped metadata
or provider warnings instead of treating them as valid protocol content.
No additional scope is selected.
[Metadata](https://docs.slack.dev/messaging/message-metadata/).

## Native mechanism outcomes

| Observation | Result |
| --- | --- |
| Existing native task in thread/loaded/list | Pass, without a Slack attachment. |
| New thread/started visible to initialized unsubscribed observer | Pass. |
| First activity of a new unsubscribed task | Pass; global thread/status/changed permits attachment after initial persistence. |
| Resume existing task with excludeTurns true | Pass; no model call or approval-policy change. |
| Native task list pagination with limit one | Pass; nonempty distinct second page and selected model metadata. |
| Actual completed helper command attribution | Pass; native thread/turn/item, unifiedExecStartup, exact command and exit zero. |
| Helper request started before subscription | Pass with repeated readiness, fresh challenge, then observed authenticated completion. |
| Separate native result command | Pass; read the staged synthetic result with no provider operation. |
| Completed-command notifications after fresh reconnect/resume | None observed; source replay still requires explicit product rejection. |
| Reconnect during readiness | Repeated readiness deltas observed, no new model turn; those deltas are not source authority. |
| Universal same-command result | Rejected: an already subscribed observer can return a result before completion, but a late observer misses command start and paged active-turn history lacks the running command. |

The selected bridge retains request plus result-read invocations. Only a fresh
challenged native completion authorizes a write. Production replay/fault
protection remains to be implemented and qualified through the direct testcases.

## Commands

Machine-specific checkout/cache/interpreter paths are represented by variables;
the probe and generated sources are disposable, not a required product tool.

```powershell
docker run --rm --platform linux/arm64 --network none --read-only --user 10001:10001 --cap-drop ALL --security-opt no-new-privileges --tmpfs /tmp:rw,exec,nosuid,size=67108864 --mount "type=bind,source=$CodexCache,target=/codex,readonly" --mount "type=bind,source=$Probe,target=/probe.py,readonly" python:3.13-bookworm python3 /probe.py
/codex/bin/codex app-server generate-json-schema --out /tmp/schema
```

The final probe/schema run exited zero; its container removed generated data.
The exact owned probe source was removed after digest verification.

## Canonical reconciliation and limits

FR-RADIO-002's five-scope statement now agrees with its AC-4, SPEC-RADIO-002,
WP-021's later groups:read/groups:write amendment and the shipped/live seven
scopes. No permission changed.

Source inspection found that ordinary task input already requires exact
attachments, but lifecycle candidates can be normalized before that check.
The selected adapter parent-classification check is therefore an explicit
implementation requirement, not a claim that the old candidate already
protects all collaboration prose.

Worker footprint, hot lifecycle, security/fault matrix, useful exchanges and
supported client/architecture cells remain unproven until T002/T003. Old results
do not qualify new code; retained resource ceilings are acceptance targets.

## Specification validation

Trusted full validation passed: exit 0, 343806 ms, anchor generation 1,
enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.
It validated the base/head above with these 40 authored specification amendments.
At that handoff only validation-status recording followed the run. T001 has since
reopened; see redesign.md. This pass does not establish current readiness.

```powershell
$env:GITHUB_BASE_REF = $Base
& $Python -I -B $TrustedBootstrap --repo-root $Repo --git-executable $Git --base-commit $Base --head-commit $Head
```

Focused schema, traces, coverage, clarification, interfaces and work-package
checks passed. `python -I -B -` with Draft202012Validator checked all three
schema definitions/references and 25 positive/negative records. Eight maximum
representable model descriptors occupy 1909 metadata bytes, below 2048.

A direct UTF-8 drift recheck also passed without the Windows locale warning:

```powershell
& $Python -X utf8 -I -B -c "import runpy,sys;sys.path.insert(0,'spec-tools/specs/tools');sys.argv=['spec-tools/specs/tools/check_spec_as_source_drift.py','--repo-root','.','--profile','agent'];runpy.run_path(sys.argv[0],run_name='__main__')"
```
