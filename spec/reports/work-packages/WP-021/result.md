# WP-021 implementation and qualification result

Current result (September 24): implementation and issue-113 repairs are merged;
the owner-selected physical Apple Silicon/OrbStack replay is complete. The
[release checkpoint](../WP-017/status-checkpoint-2026-09-24.md#a--reconciled-evidence)
reconciles later evidence: Settings/reply recovery is complete in PR 141;
Stop/Delete qualification passes below, with repository review pending.
Physical mobile remains owner-deferred. A subsequent official Codex update
exposed a separate WP-006 quiescence defect, recorded below for correction.
G8R and G10 are accepted by the owner's verdicts under `spec/reports/gates/`; cells
recorded below as unproved, pending or deferred stay mandatory for G9.
The dated sections below preserve their original observations; later results
supersede earlier failures, open-PR statements and storage-policy instructions.

## Bounded Slack recovery and durable Retry-After (2026-12-05)

The Hub used to read forward without a fixed latest timestamp and kept a reply
read throttle only in the running service. Recovery now persists the original
upper bound with the last confirmed message, and a second disconnect schedules
the following interval. The Slack transport checks the persisted deadline for
the same app, workspace and reply method before sending a request.

The long recovery test exercised 1,394 replies, nine open questions, an HTTP
429 and a recreated controller and transport. The HTTP fixture asserted the
actual query bounds and counted requests from a sibling sharing the quota and
another workspace. A separate regression covers Slack returning the newest
slice first. A controller regression reproduced a newer active-turn steer
overtaking older ordinary text admitted while idle, then verified provider
order across both admission states.

The installed ARM64 qualification used two disposable Project A chats, Slack Web
and Codex Desktop. The test stopped the Hub with three Slack prompts offline,
injected one HTTP 429 with a 40-second Retry-After on the paginated route,
sent a live prompt and restarted the actual Hub again during the pause. A
fifth prompt was posted while it was stopped the second time. Successful
history responses came from Slack. The test capped pages at three replies
on the disposable route to force pagination. The release build omits the
test hook and page-size override.

The Hub restarted with 33.95 seconds left on the deadline. Its first resumed
request used the saved lower checkpoint and original ceiling, 1.50 seconds
after expiry. Wire timestamps stayed within the appropriate interval. The
following interval covered the second outage. All five user items appeared
once in identical order in Slack, the native transcript and the installed
Desktop window. The sibling chat delivered a live prompt to Codex in 0.61
seconds while reply reads were paused.

| Measurement on the recovering chat | Elapsed |
| --- | ---: |
| New Slack prompt to native Codex user item | 43.28 s |
| New Slack prompt to first observation in Desktop | 72.44 s |
| First recovery history request to full delivery and reconciliation | 45.71 s |
| Initial Hub start to full delivery and reconciliation | 61.17 s |

Desktop timing includes bringing the test chat back into view and is an upper
bound on rendering latency. An earlier run with a short-lived active turn
also confirmed the existing visible stale-target rejection when that turn
ended before deferred steering. The successful ordering run kept the target
active through recovery.

Trusted full validation passed before implementation on the tree published at
`9b91150` against `c98619d`. Local acceptance on the tree published at
`294059b` used `cargo fmt --all -- --check`,
`cargo test --locked --offline --workspace --all-targets --all-features -j 2 -- --test-threads=1`
and `cargo clippy --locked --offline --workspace --all-targets --all-features -j 2 -- -D warnings`.
The workspace suite passed 1,723 tests with 32 ignored. The external gateway
restart and quota qualification remains tracked in issue 241.

## Slack follow-up ordering and the native pending list (2026-12-05)

The prior WP-021 contract required ordinary messages to wait in the Hub FIFO.
An owner could post to Slack while a native turn was active, yet Codex received
the text only after that turn’s final report. The old tests asserted that wait.

Trusted full canonical validation passed at `3b1a140` against `8fc83c1`
before implementation. The ARM64 candidate built from `b571be0` was exercised
on an isolated Project A task with Codex 0.172.0. In two active turns, an original
Slack Web question appeared once in the same Desktop turn above the final
report and once in Slack above the matching report. The connected-route run
observed the native user item within 1.84 seconds of starting the Slack send.
Its Slack report followed its question by 77.8 seconds.

Two explicit Slack queue requests appeared in Desktop’s pending list. The
owner-side Desktop controls edited one and deleted the other. Only the edited
text ran in the next turn and its result reached Slack. A separate run edited
and removed submissions through the native API with the same outcome.
A duplicate Slack delivery and a frozen stale target are covered locally.
The seven-page recovery test with nine open questions and a process restart
checks native dispatch sequence across recovered and live text.

Local acceptance used `cargo fmt --all -- --check`,
`cargo test --locked --offline --workspace --all-targets --all-features -j 2 -- --test-threads=1`
and `cargo clippy --locked --offline --workspace --all-targets --all-features -j 2 -- -D warnings`.
The suite passed 1,722 tests with 32 ignored. The live tests used Slack Web
and macOS Desktop.

## Desktop question closure under native notification traffic (2026-12-04)

On the locally built ARM64 Hub from merged revision `e64d625`, a Slack
option and a write-in appeared in the installed Desktop window. A fresh
pasted Slack message reached Codex once and its reply returned to Slack once.
In a separate two-question turn, selecting the first answer in Slack removed
its Desktop controls. The remaining Desktop form contained only the sibling
question. Selecting its option in the actual Desktop window retired the same
Slack card. No Codex changes were required.

The first Desktop-originated card edit took 143 seconds after native answer
acceptance. A second turn reproduced the delay at about 36 seconds. On the
second turn an independent subscribed client received the answer after 282
frames outside the task and 62 notifications for the task. These counts
describe the observation client. They do not identify every frame that was
queued on the Hub connection.

The driver returned the same empty poll result for an idle transport and
for the first irrelevant native frame. The controller then yielded to the
Hub before reading an answer already behind that frame. The regression
`desktop_answer_behind_unprojected_notifications_yields_and_closes_its_question`
failed on the previous implementation after just one of 320 irrelevant
frames. The updated driver processes already-available irrelevant frames for
up to 64 frames or 20 ms per poll, leaves the rest queued and yields on
observable work. It preserves the existing paths for native items, errors and
disconnects. The batch and time budgets govern scheduling only.

On the patched Project A Hub, Slack Web accepted the first option and the Desktop
window presented only its sibling for selection. Selecting that sibling in
Desktop retired the exact original Slack card within two seconds by the
provider's edit timestamp. The observer had received 132 task notifications
and 23 other frames by the second answer. This was a separate live run with
a different traffic mix. At revision `fc83c8e`, the workspace passed 1,720
tests with 32 ignored. Formatting, strict workspace Clippy and the focused
driver regression passed using the commands in the next section.

The image replacement also exercised network restoration. The replacement
Hub initially had only its system network. Its Project A session failed to connect
until the existing Runtime Controller restored the project network and the
route. In the timed rollout the project became available at 60 seconds and
the disposable attachment finished reconciliation at 75 seconds. A healthy
Hub process alone did not establish Project A readiness. Only the qualification
image logged the static session error class to observe this transition.

## Continuous recovery and concurrent answers (2026-12-04)

The owner accepted distinct Slack and Desktop submissions to one asynchronous
question as consecutive user messages. The December 3 upstream release hold
is superseded. The regression
`overlapping_slack_and_desktop_answers_preserve_two_items_and_close_only_one_question`
checks different and identical answer text under distinct native message IDs.
It checks their order, one closure, an open sibling and suppression of a
second dispatch on a stale Slack submission.

On the installed Project A app-server and Slack Web, nine questions were open in
one disposable task. The Hub received 24 synthetic provider messages on that
task. An owner paste arrived with the Hub stopped. A second paste arrived on
that task during recovery, and a third went to another task. The qualification
image used four replies per page on the disposable task only. A real container
restart occurred after three incomplete Slack API pages. The walk resumed and
reached the last page. Desktop subsequently showed the two pastes exactly once
in provider order. The other task received its paste once and returned an
answer in Slack. All 24 samples remained single copies. The 41 Radio messages
on the first task had 41 distinct Slack presentation IDs at verification.
A separate read of the existing long Project A thread retrieved 1,176 distinct
replies in six production-sized Slack API pages.

On the ninth Slack card, selecting an option created one matching user item
in Desktop. A write-in on a different card did the same. On a third question,
an actual Slack form submission and a separate authenticated native client
sent different replies against the same turn and question. Desktop showed
two user items with distinct IDs in native acceptance order. Slack displayed
both in that order and retired the original card. Four other cards remained
available after an independent native answer closed a fifth question.
Submitting its already-open Slack form produced no additional native answer.
Slack App Home listed the four remaining requests, and selecting one opened
the corresponding options. Desktop history was read through the installed
Desktop connection. The native overlapping submission used the app-server
protocol. One browser attempt stayed on the initial loading view. Reopening it succeeded.
Six subsequent consecutive card opens displayed the correct option and write-in
controls within 1.5 seconds, including four cancel-and-reopen cycles. The
source of the single loading-view incident was not established. Physical
mobile interaction was outside this run.

The workspace at `dc69823` passed 1,719 tests, with 32 ignored. Formatting
and strict Clippy passed. The focused, simulated 1,394-reply restart, form
expiration, blocking-request recovery and indexed-receipt checks from the
December 3 run remain covered by the workspace suite. Local commands included

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -j 2 -- -D warnings
cargo test --locked --offline --workspace --all-targets --all-features -j 2 -- --test-threads=1
cargo test --locked --offline -p spacesuit-radio --lib overlapping_slack_and_desktop_answers
docker restart --time 3 spacesuit-radio-hub
spacesuit radio status
```

## Continuous recovery and concurrent answers (2026-12-03)

The owner retained the first-answer-wins requirement and held merge, image
rebuild and deployment pending upstream enforcement. On the installed Codex
app-server 0.172.0, two independent authenticated clients read the same open
async question in a disposable thread. Both submitted different answers with
`turn/steer`, the same expected turn and question item, and distinct client
message IDs. Both operations succeeded. A subsequent `thread/items/list`
read contained both answers. The published native request checks the expected
turn and offers no atomic check of the question's unresolved state. This
case concerns async questions. The native server-request response protocol
for blocking questions is separate.

The Hub now installs the route before polling Slack history. It saves only
chronological progress that Slack history confirms. A live envelope can be
accepted during catch-up without advancing that position. Each service step
can process another page; a provider retry leaves the route available.

- `cargo test --locked --offline -p spacesuit-radio --lib long_slack_history_`
  exercised seven simulated Slack HTTP pages through the real adapter.
  They contained 1,394 distinct replies plus the parent, including seven
  historical owner inputs. A newer live input was delivered twice. The first
  service process exited after page three, with nine questions open. A second
  process reopened the encrypted spool and controller state, requested page
  four using the saved timestamp and completed the walk. All eight owner
  inputs were running or queued once in provider order. All nine question
  locators survived. The service dispatched the exact option selected for
  question eight to the fixture driver before the remaining pages finished.
  After the original authorization window, question nine still received a
  fresh submission token.
- `cargo test --locked --offline -p spacesuit-radio --lib ninth_question_`
  opened the ninth of twelve async questions using the native source with
  eight approval displays already resident. App Home exposed nineteen
  pending requests exactly once across three pages. The Slack transport
  test opened a loading modal, updated its exact view and hash, and decoded
  a submitted form with the newly issued token. Separate tests covered
  write-ins, option integrity, expired forms, two forms open on one Slack
  question, closing its original card and preserving its siblings.
- A disposable chat on the installed app-server produced nine simultaneously
  open async questions. On a separate retained blocking-question chat, a
  same-connection `thread/resume` replayed the live JSON-RPC request,
  original request ID and options. The blocking driver test accepts only
  the exact replay for the selected question.
- `cargo test --locked --offline -p spacesuit-radio --lib completed_input_index`
  exercised 32,768 terminal Slack inputs, including Settings. The indexed
  file grew beyond 4 MiB; the active checkpoint stayed below 4,000 bytes.
  After reopen, an old exact retry matched and changed content or job
  identity conflicted. A separate sealed-turn test kept an earlier
  unconfirmed receipt and pending delivery through compaction, restored
  confirmed sequence numbers, suppressed a verified late notification and
  rejected changed content.

Local validation used implementation revision `f5472fb` based on
`91b5f45`. The workspace passed 1,718 tests with 32 ignored. Radio passed
552 tests with one ignored. Formatting, strict workspace Clippy and the
Hub's third-party notice generation passed. Both SQLite packages appeared in the generated
notices. The commands ran without building or publishing a Hub image.

```sh
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -j 2 -- -D warnings
cargo test --locked --offline --workspace --all-targets --all-features -j 2 -- --test-threads=1
cargo about generate --workspace --all-features --locked --fail --config release/about.toml --output-file "$TMPDIR/THIRD_PARTY_NOTICES.txt" release/third-party-notices.hbs
```

The combined Slack Web and Codex Desktop journey, simultaneous submissions
on an enforcing upstream, and responsiveness of a second live chat during a
Hub restart remain release checks. The installed Project A Hub stayed on
`spacesuit-radio-hub:local-253db9b`. The earlier live acceptance on that
image is recorded below.

## Slack input recovery on a populated thread (2026-12-03)

On the installed December 1 Hub, clicking an unanswered question in the
affected Project A thread opened **Request unavailable** in Slack Web. The native
turn was active. Three owner messages that day, including a 3,538-character
paste, were visible in that Slack thread and absent from its Radio job
journal. The outbound conversation had continued updating.

An authenticated read from the Hub's published Slack watermark returned
four pages of 200 replies followed by 62 replies. Each page also included
the parent. The adapter rejected the first 201-row page and the Hub never
finished opening the service that handles input and question forms for that
attachment. The December 1 qualification checked native-to-Slack recovery.
The November question qualification used a short Slack thread.

At `253db9b` the adapter counts replies separately from their exact parent.
It disregards mutable reply-summary fields on the parent while comparing
repeated rows. The reply limit, page limit, content-conflict checks, and
watermark rules still apply. A read-only qualification passed all five
actual provider pages through the changed Rust reconciliation method. It
recovered the 14 owner message IDs in order, including an attachment.
The read-only check did not dispatch any of those inputs to the live chat.

A separate, newly created Project A chat on the installed Hub provided the
short-thread control. Slack Web opened two real question forms. A selected
option and a write-in each appeared in Codex Desktop, and both original
cards closed. Slack Web also accepted a 3,538-character multiline paste.
Native history contained its exact text once, and Desktop and Slack displayed
the resulting reply. This control used synthetic messages.

The full trusted verifier passed before implementation at `4ed89bb`. All
16 focused history tests passed. The workspace passed 1,710 tests with 32
ignored. Formatting, strict Clippy and the local ARM64 Hub build passed.
The workspace, Clippy, history-test and verifier commands are the same as
in the December 1 section. The image was built with the following command.

```sh
git archive 253db9b | docker build --platform linux/arm64 -f images/radio-hub/Dockerfile -t spacesuit-radio-hub:local-253db9b -
```

The owner selected forward-only recovery. With the Hub stopped, advanced
only the affected attachment's input watermark to a verified Slack reply
that covered all 14 earlier owner posts. Installed the candidate with
`spacesuit radio ensure --image spacesuit-radio-hub:local-253db9b`.
The same Project A chat and both project network endpoints remained attached.
The Project A environment stayed running. Normal Slack history reconciliation
completed on the affected thread with zero earlier posts admitted.

In the original review thread, a previously failing Answer button opened
three choices and a write-in field in Slack Web. Dismissed the form without
answering the owner's question. In the disposable Project A chat on the newly
installed Hub, used macOS Paste in the Slack thread composer to send a fresh
3,538-character multiline reply. Codex Desktop showed the exact paste once.
Submitted one offered choice and one write-in. Desktop showed each answer on
its corresponding native question, both original Slack cards closed, and
Codex's final reply with both answers appeared in Slack.

## Large native chat recovery (2026-12-01)

The Hub was running and Desktop could read the active chat. Radio marked the
environment unavailable when recovery requested all 61 turns and their tool
output in a single response. The native response measured about 81 MiB. The
environment session permits 16 MiB per frame. The full-history request dates
to commit `105a09e2` on August 30. Earlier short-chat recovery and question
tests did not exercise this size boundary. The event that first interrupted
delivery was not established.

The installed ARM64 Hub at `c2f88cd9db5f` resumed the same chat against
Codex 0.172.0. It read metadata, paged through turns and items, and deferred
command and MCP output. The largest item page measured during the diagnostic
read was 214,874 bytes. The existing environment session limit, Slack
attachment, and message identities were preserved.

Before recovery, all 214 previously recorded messages matched native
identities and content digests. The owner approved the remaining 419
messages (69 user and 350 assistant). After delivery, a fresh authenticated
native read matched all 638 observed messages, including five more that
appeared during recovery. There were zero missing identities, digest
conflicts or pending deliveries. Slack readback found 424 conversation
replies on the original attachment during recovery, in the native speaker
order. A visible text sample matched every reply, including the displayed
answers to structured questions. The live Project A environment and its Codex
app-server continued running.

The trusted verifier passed before implementation at `e1495e2eea41`. The
focused history tests passed all 14 cases. The workspace passed 1,708 tests
with 32 ignored, including recovery after delivery. Formatting, strict
Clippy and the local ARM64 Hub build passed. The base revision and external
validator invocation are recorded under the November 27 result below.

```sh
cargo fmt --all -- --check
cargo test --locked -p spacesuit-radio --lib history_ -- --test-threads=1
cargo test --locked --workspace --all-targets --all-features -j 2 -- --test-threads=1
cargo clippy --locked --workspace --all-targets --all-features -j 2 -- -D warnings
git diff --check a61d8820df96..HEAD
git archive c2f88cd | docker build --platform linux/arm64 -f images/radio-hub/Dockerfile -t spacesuit-radio-hub:local-c2f88cd -
spacesuit radio ensure --image spacesuit-radio-hub:local-c2f88cd
```

## Asynchronous question round trip (2026-11-27)

The October phone and Slack Web qualification exercised the native
`item/tool/requestUserInput` server request. The November conversation
qualification checked completed assistant text across clients. The Project A
incident used `request_user_input_async`. Radio published the question's text
and dropped the structured choices carried by its assistant item. The plain
Slack reply queued during that turn and reached the following native turn as
an ordinary user message.

Tested the installed Linux ARM64 Hub built from `59dceb523b65`, Codex CLI
0.171.0 in Project A, Codex Desktop 26.1120.50957 (30866) on macOS 27.2.1 arm64,
and Slack Web in Chrome 158.0.8127.88. A disposable chat ran four real turns,
including a turn sent from the Desktop composer. The initial candidate
delivered the selected answer to Desktop but failed to edit the Slack card.
The corrected Hub resumed the running turn, closed the answered card, and
kept the other two forms usable. Both project network attachments were
restored during Hub replacement. The Project A environment and its app-server
continued running.

| Action | Observed result |
| --- | --- |
| Select an offered option and type an original answer in a second Slack form | Desktop displayed the exact values during the active turn. The first card closed while its siblings stayed actionable. A third answer from Desktop closed its Slack card. Codex returned all three answers. |
| Answer the other question from Desktop before choosing between two 95-character options in Slack | Slack closed only the Desktop-answered card in the still-active turn. The Slack form showed both full options, and the second numbered selector returned the entire second value. |
| Hold a populated Slack form open, then answer its question in Desktop and submit the old form | Slack visibly rejected the stale submission. Native history contained one answer for that question. The separate free-text form accepted a new answer and the turn completed. |
| Start a turn in the Desktop composer and select a choice in its Slack form | The same Desktop chat showed the selected value, Codex replied with it, and the original Slack message lost its action. |

Across the four turns, authenticated `thread/read` returned eight answers,
each associated with the expected native item, question index and title,
with matching text and no duplicates. The eight original Slack cards read
`Question closed.`. The November run exercised Slack Web and macOS Desktop.
The physical-phone result below applies to the October server-request form.

Local checks used base `a61d8820df96`, approved spec `2eb009ebbd8d`, and
test revision `a0052d46fba6`. The full trusted validator passed before
implementation and on the revised contracts. Reproduce the local checks
with the package's external trusted verifier and these commands.

```sh
cargo fmt --all -- --check
cargo test --locked -p spacesuit-radio --lib async_question -- --test-threads=1
cargo test --locked --workspace --all-targets --all-features -j 2 -- --test-threads=1
cargo clippy --locked --workspace --all-targets --all-features -j 2 -- -D warnings
git diff --check a61d8820df96..HEAD
git archive 59dceb523b65 | docker build --platform linux/arm64 --file images/radio-hub/Dockerfile --tag spacesuit-radio-hub:local-59dceb5 -
```

The trusted check used an external copy of the bootstrap from the base
revision, the validator's Python environment, and this invocation.

```sh
GITHUB_BASE_REF=main "$validator_python" -I -B "$trusted_bootstrap" --repo-root "$PWD" --git-executable "$trusted_git" --base-commit a61d8820df968ad659149e996ac2f363f01eabbb --head-commit "$(git rev-parse HEAD)"
```

All three focused regressions passed. The workspace run passed 1,706 tests
with 32 ignored. Strict Clippy, formatting and the local image build passed.
Earlier parallel runs each encountered a fixture collision in an unrelated
test, once in Hub state locking and once in the CLI diagnostic bundle. The
complete single-test-thread run above passed.

Files changed by this continuation are grouped by owning directory.

- Radio source under `crates/spacesuit-radio/src/` includes `driver.rs`, `driver_async_questions.rs`, `driver_contract.rs`, `controller.rs`, `controller_questions.rs`, `controller_conversation.rs`, `contract.rs`, `state.rs`, `hub.rs`, and `slack_transport.rs`.
- Module contracts and acceptance cover `SPEC-CODEX-002-CONTROL.md`, `FR-RADIO-004-AGENT-DRIVER.md`, `SPEC-RADIO-002-SLACK.md`, and `TC-ACC-RADIO-003.md`.
- Shared interfaces cover `codex/IFC-CODEX-SESSION-001.md`, `codex/IFC-RADIO-AGENT-DRIVER-001.md`, `codex/schema.json`, `radio/IFC-RADIO-PROVIDER-001.md`, and `radio/schema.json` under `spec/system/interfaces/`.
- WP-021 records include `spec.md`, `plan.md`, `tasks.md`, and this `result.md`. The operator guide is `docs/guides/radio-and-slack.md`.

## Amended lifecycle proof and remaining acceptance

The [September 24 lifecycle verification](#lifecycle-interruption-and-retry-verification-2026-09-24)
closes checkpoint B's identified interruption/retry boundaries, combining live
installed-operation evidence with the existing durable-store reopen tests.
The [empty-Hub and absent-route verification](#empty-hub-and-absent-route-verification-2026-09-24)
closes checkpoint C with live provider/relaunch/removal observations and the
existing counted-I/O regression. The Fresh verification below closes D's
desktop cells. The current-Codex section below completes Settings, reply/file
and permission-recovery behavior for E. The teardown verification below
completes G's functional checks; physical mobile is owner-deferred F.
G8R and G10 are not yet accepted.

## Stop and Delete teardown verification (2026-09-24)

T018 implements the owner's direction to terminate unfinished work during
teardown. Stop/Delete now fence the selected route, release actual Hub worker
I/O and invoke the existing runtime operation. They do not query every task's
history, send automatic per-task interrupts, or await Idle, approvals or Slack
delivery. Ownership, original-request reconciliation and saved-state durability
remain enforced. Restart retains its existing behavior. No service, dependency,
store or wire field is added; the interface document's behavior revision is
4.0.0 while the unchanged wire contract remains 3.0.0.

Canonical revision `5f878713626d59f281af6b0abf4e093a32696639` passed full
trusted validation before implementation, with exit 0 in 394,106 ms and the
unchanged enforcement root recorded for PR 141 above. Implementation is
`b39fe0f20bf8ff0dcd21e9b6731b6ce7ac4f58f8`; final source
`42cbc7396a8795b04d32d8465f787f6a9203c174` also restores App Home's Available
state and Stop control after an exact retained relaunch. Its regression failed
before the one-line correction and passes afterward.

- Windows: `cargo fmt --all -- --check`, strict workspace Clippy and
  `cargo test --workspace --all-targets --all-features --locked --offline -j 2 --quiet`
  pass: 1,025 tests, zero failures and 19 existing opt-in ignores.
- Linux: release Radio library tests pass 469 tests, zero failures and one
  existing opt-in ignore; strict all-target/all-feature Radio Clippy and the
  release Hub build pass at the final source revision.
- Hosted Apple Silicon and Intel: [run 36093670839]([historical workflow run])
  checks out that exact final source. Formatting, strict workspace Clippy and
  1,127 tests pass on each architecture, with zero failures and 19 existing
  opt-in ignores each. This is not a new physical-runtime or packaging claim.
- Deterministic Stop/Delete tests cover active, archived, deleted and
  unavailable tasks, plus absent compute for Delete. A real session and
  Controller transport observe released services and the exact request,
  with no additional task/HTTP calls or fabricated task settlement. Pending
  approval, queue and delivery state remains unchanged.

The installed local Hub image `spacesuit-radio-hub:checkpoint-g-teardown` is
`sha256:221c22c42f74b525084270c4b99cc1eeef9dda39cd12b92004fbe93484a85907`;
its binary SHA-256 is
`423a39f503c5f8da581563544753952e4bd16c1dbcf5a777a215fbc925b5811e`.
Only the Hub binary changed; the already qualified local base and Controller
were retained.

Live Slack qualification first completed the original archived-task Stop
request after installing the correction, with one Controller cycle and no
journal reset. A second Stop on final source ended an actively sleeping
Codex 0.157.0 task: its result arrived about 1.68 seconds after admission,
without waiting for its five-minute command. Normal
`spacesuit launch --project <fixture> --format json` returned Ready in
40.19 seconds. The start marker appeared exactly once, its finish marker was
absent, previous workspace/permission-test files survived, and the same
task was not replayed. App Home returned to Available with lifecycle controls.

Final native `spacesuit remove --project release-checkpoint-live --yes --format json`
completed in 14.41 seconds. The container, network, contained workspace/history,
native active record, Hub route/attachments and Controller environment/profile
were absent. Owned SSH/setup registrations were removed, and App Home showed
zero environments and tasks. This final live deletion used the native command;
the fixture was not a registered Fresh template, so its App Home did not offer
Delete. Confirmed remote Delete's task-state permutations are the deterministic
evidence above, alongside the earlier live deletion and interruption evidence.

The task-owned Fresh worker exited through `radio fresh disable`; the build
container, superseded Hub image, 25,692,049 bytes of build files and extra Slack
tab are absent. The installed Hub and unrelated owner workloads remain intact.
The small local fixture configuration remains for the immediately following
WP-006 updater reproduction. Final trusted review and merge remain pending.

## Updater defect exposed by the next official release (2026-09-24)

During G, a normal launch advanced official Codex from 0.156.1 to 0.157.0 while
the prior app-server was still running. The old package was removed; the first
subsequent tool command failed because its code-mode host no longer existed.
The command had not executed. Native Stop then failed with
`OPS_BACKEND_FAILURE`; stopping the exact disposable container and relaunching
restored a working current app-server. This recovery is not counted as a normal
Stop pass.

The existing updater's root quiescence probe cannot read the developer-owned
process's `/proc/<pid>/exe` link with all container capabilities dropped. The
same read as the developer succeeds, while root's failed read is suppressed
and incorrectly treated as no running Codex. Both the preflight and publication
guard need correction under WP-006 T008's existing active-update deferral
requirement. No capability or permission expansion is approved or needed for
the diagnosis. This newly observed defect does not invalidate the earlier
0.156.1 task/file evidence, but current-release updater qualification is open.

## Current Codex socket and permission recovery (2026-09-24)

This supersedes the updater prerequisite reported in the session-verification
section below. PR 140 is merged as `ad093c62f1a2483665b6dba32441744ee4844fcf`.
Its normal updater installs official Codex 0.156.1, resolves the retained
operation through the existing journal, and supports Stop/relaunch on the
same workspace/history. The earlier lock observation was transient; it is
not a remaining permanent cleanup failure.

Codex 0.156.1 exposes the managed socket through an alias. The session adapter
now resolves its controller-authored endpoint and still requires a Unix
socket. An actual local WebSocket test covers direct and aliased endpoints
and rejects regular files, directories and dangling aliases. No session
contract, file-transfer protection, authority or dependency changes.

Helper source is `f73d3be0c71a905c3cf27ec2e3e09955a25fe7f4`; its binary SHA-256
is `f0db2557339edfd27f0371622c05e5923de16ed69eda0c8f8119c594e340ca20`.
The local base image is `spacesuit-base:checkpoint-e-socket-alias`,
SHA-256 `06a85134b0a88a06cd752fa37fddf9c125dea182452aef5f92dff937f0b17047`.
Public `launch --rebuild` retained the fixture's workspace and original
history, installed current Codex, and returned native, Radio and lifecycle
Ready. The derived project image is
`9c2ac6b85b2891e9034d8d5b1d452744d0d1f5fab49f7a3c89e66994005a7636`.

A real Slack task wrote a synthetic result file and entered a bounded wait.
After its execution marker appeared, public `radio stop` and `radio ensure`
restarted only the Hub. The original conversation received exactly one final
reply and one 23-byte attachment with the expected bytes; its execution marker
still contained one line. This passes active-work artifact recovery. The exact
lost-acceptance cutpoint remains covered by the deterministic tests, not
inferred from this live restart.

A subsequent environment Stop/relaunch exposed a separate native permission
reset: the legacy sandbox selection resumed as Workspace, and the task could
not write its result directory. An isolated current-Codex probe reproduced
that reset and proved that named Full Access and Read Only profiles both
survive app-server restart. Radio therefore selects the equivalent built-in
`:danger-full-access` profile when creating a task. Resume remains free of
policy overrides and uses Codex's saved selection. No permission store,
history parser, migration or broader authority is added. Official Codex
0.153.2 also accepts this same profile request.

The profile change is in source `b4dc05a1f66a0e6ccbea115a7defea63b6ac2af4`.
Its canonical amendment `1aaba4f7b0725541e5eb3d7f8dad0e91d634ba09` passed full
trusted validation against `ad093c6` before implementation (370,856 ms).
The first preflight caught a missing testcase reference; it was corrected,
without tooling or policy changes. Windows formatting, strict workspace
Clippy and all 1,035 tests pass, with zero failures and 19 existing opt-in
ignores. The existing start/resume regression tests also pass.

Linux strict Clippy for the two affected crates passes. Their release tests
pass 512 tests with zero failures and one existing opt-in ignore. The Hub
release binary SHA-256 is
`27d9be69ebc2fcf79c6d660383efd805dc7426d567c4c585f4fd8f3633ba3ed3`;
the installed local image `spacesuit-radio-hub:checkpoint-e-native-profile`
is `sha256:3792e6f312f3818cd242770cbf004b09396ac7e97c02ec5c7c5276db780d6913`.

A new real Slack task created under the named profile produced its first
20-byte result attachment. Normal Stop/relaunch returned native, Radio and
lifecycle Ready; a second request in the same Slack/native task produced
the second 20-byte attachment. Both match SHA-256
`6594f9698b401f441ba01fc89d0a1db437eea318a692f9d0e9ff4fd9d2b5f938`.
There is exactly one before and one after execution marker, one corresponding
reply/file per request, and two native turn contexts, both retaining the
same named Full Access profile. This passes E's same-task file and permission
recovery. It does not silently migrate the earlier task that lacked a saved
profile, or claim a live filesystem-denial test for the isolated Read Only
profile probe.

The transient profile probes and all build/compatibility containers are
removed. The single disposable environment is temporarily retained for the
immediately following G check; installed Hub/Controller images remain in use.
No owner workload was removed. The task's 173,159,119 bytes of disposable
build files and its extra Slack browser tab are also removed.

[PR 141](https://github.com/spacesuitdev/spacesuit/pull/141) merged as
`2e555c4d062325e46d41375bf9006d1d35e6566f`. Final trusted validation of
`7b508de1106f4f9d77bd04d1e03ae5ce09325704` against `ad093c6` passes
with validator exit 0 in 385,103 ms and the unchanged enforcement root
`sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`.
The single consolidated [hosted Mac run 36037223244]([historical workflow run])
checks the exact merged revision, including PR 140. Apple Silicon and Intel
each pass formatting, strict workspace Clippy and 1,138 tests, with zero
failures and 19 existing opt-in ignores each. Checkpoint E/T017's bounded
behavior and review are complete. This adds no physical-platform,
signed-package or aggregate gate claim; G retains the one disposable fixture.

## Archived-task Stop observation (2026-09-24)

Checkpoint G now has a current reproduction. On the same Codex 0.156.1
environment, App Home successfully archived the completed disposable task;
its native rollout moved to archived sessions and it disappeared from active
work. App Home then admitted retained Stop, fenced the route and displayed
Stop pending. The durable lifecycle job remained at zero Controller cycles,
and the compute container continued running. Thus G is a real current defect,
not merely an old unverified observation.

The previous contract required fresh native Idle for every attached task.
The owner approved removing this barrier on September 24 and clarified that
active work need not finish either. T018 replaces per-task interruption and
settlement with route fencing, actual Hub worker I/O release and normal runtime
shutdown. Stop retains saved data; Delete removes only confirmed owned data.
No task completion or delivery is promised for work cut short by teardown.
The subsequent teardown verification above supersedes this failure. No journal
reset or fabricated settlement was used.

## Session reply and command recovery verification (2026-09-24)

Checkpoint E/T017 implements the owner-approved bounded session amendment.
The v3 endpoint retains only the latest response, accepts consecutive request
IDs and rejects changed, older or skipped requests before effects. Successful
traffic no longer retires the session by cumulative response count or bytes.
Recovery adopts an unacknowledged turn only when one exact native user-message
command ID proves ownership in the retained thread. It uses ordinary durable
acceptance/delivery and reconstructs the existing job's result-file mapping.
No service, dependency, store or persistent field is added.

The canonical amendment at `443ce291099e53f6b270f3de32f47fa6e4c060cd`
passed full trusted validation against merged `b423ca618f5b7921090b3168e672bf9747d6019e`
before source changes. Implementation source is
`2357f5677b8123a84f56cc285236da66c271e2a7`.

- Windows: `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets --all-features --locked --offline -j 2 -- -D warnings`
  pass. `cargo test --workspace --all-features --locked --offline -j 2 --quiet`
  passes 1,033 tests with zero failures and 19 existing opt-in ignores.
- Linux: `cargo test --locked --release -j 2 -p spacesuit-agent-session -p spacesuit-radio`
  passes 511 tests with zero failures and one existing opt-in ignore. The two
  release binaries build with the same source and local builder image.
- Hosted Apple Silicon and Intel: [run 36011323280]([historical workflow run])
  checks out the exact implementation revision; formatting, strict Clippy and
  1,135 tests pass on each architecture, with 19 existing opt-in ignores each.
  This is hosted Rust evidence, not another physical runtime qualification.
- Deterministic regressions cover 4,096 idle polls followed by a request and
  reply, more than 250 MiB of cumulative valid output without retained output
  accumulation, latest-request retry and invalid sequences. Native recovery
  covers active/completed/failed/interrupted turns, missing/ambiguous/crossed
  proof, unchanged and refreshed observations, protected waiting work, owned
  result collection and durable reopen without a second acceptance/delivery.

Local image identities:

| Artifact | SHA-256 |
|---|---|
| Base, `spacesuit-base:checkpoint-e-session-v3` | `10d58ebeb2d8cef0579e8696ee2c1326222631a9b7e5b31dcb974af413543390` |
| Hub, `spacesuit-radio-hub:checkpoint-e-session-v3` | `be5486813efa009c285937787c04322665ba2ddd978e1e248fb651d29cdb99b0` |
| First derived project image | `2bd80d801dc25794c31c9c84f71d3e657a481b5704ae3ab21de0092d6bee9b3f` |

A disposable Windows/Docker Desktop environment runs Codex 0.153.2 and actual
Slack Web in Chrome. The old matching images completed a baseline turn. With
the new Hub and old environment, a follow-up caused no new native turn; after
`spacesuit launch --rebuild` installed the matching project image, that input
completed once in the same conversation. A further turn read the retained
workspace file and confirmed earlier conversation history. Returning both
peers to the previous versions also completed a same-thread turn with the
same retained file and history. Re-upgrade returned Ready with the same
logical environment. These are local images; public distribution is deferred.

A disposable, in-memory client also exercised the rebuilt environment endpoint
through 4,096 consecutive real idle polls and then a successful exact-thread
native read: 4,103 operations completed on the same accepted connection. The
client used the existing session protocol, retained no helper or raw transcript,
and created no native turn.

The first active-work Hub restart completed the original shell wait and
published its final reply, with exactly one line in the execution marker.
Its requested attachment was not produced: after the earlier environment image
replacement, Codex 0.153.2 had resumed this conversation with the configured
Workspace sandbox rather than its initial full-container policy. The reply
reported that the controlled result directory was read-only. This is not a
successful attachment-recovery result or proof that permission selection
survives image replacement. A fresh-task artifact check follows separately.

The current official Codex release is 0.156.1. The normal automatic updater
failed before changing the active package because its exact 11-entry archive
list excludes the new official voice resources (54 entries in the verified
package). SHA-256 is
`8b711520beddf385467b8da4d2c93736637c6ba1e46811cf0d8606b7c490b6f6`.
The original 0.153.2 installation remains active and temporary extraction files
were removed. Recovery inspection exposes an uncertain update operation;
subsequent ordinary launch refuses a different app-server socket observation,
and Stop/removal report an operation in progress. These are current failures,
not successful cleanup. Preserve the disposable fixture for the focused updater
and recovery repair; do not reset its journal or weaken process ownership checks.

E remains open for the final live artifact recovery check and fixture cleanup.
The session changes have passed the bounded automated, hosted and live evidence
above; the updater dependency and permission-reset observation are not fixed
or waived by this change. Committed-source review validation belongs with its PR. The exact lost-acknowledgement cutpoint is
proved by deterministic fault tests; successful live reruns do not establish
the unavailable historical counters for the original interrupted turns.

## Settings and formatted-reply verification (2026-09-24)

Checkpoint E exercises T004 and TC-ACC-RADIO-003 on native Windows, Docker
Desktop and actual Slack Web in Chrome. The canonical amendment at
`955dd28e74f093d197ac1d449c7ce25084aa96be` passed full trusted validation
against `272cde5323c92d4d5c76365a9f539d10c4072ef1` before implementation.
The disposable environment uses Codex 0.153.2 and the existing local images;
the native CLI is D's separately built `255900fc4520` candidate. Mobile remains
owner-deferred F. This section does not accept G8R or G10.

| Check | Observed result |
|---|---|
| Read-only Settings | Open, Refresh and Close preserved the existing job, selection revision 0, empty queue/outbox and absent active turn. |
| Idle mutations | Native effort selection changed Unset to low, then native model selection changed Astra to Sol while preserving low. Each produced one successful Settings job; revision advanced to 2 without a model turn or success chat message. |
| Active mutations | A bounded synthetic shell wait held one turn active. Native Settings changed effort to high and then model to Astra, preserving high. Revision advanced to 4 while the exact same active turn remained. Releasing the wait completed that turn normally, with no extra turn or interruption. |
| Next turn and recovery | The next real turn's native context used `gpt-6-astra` and `high`. Actual transport renewals preserved the active waits and their final replies. Reopening Settings after Hub replacement displayed the previously confirmed Sol/low values before the active changes. This proves those observed recoveries, not the unresolved dispatch boundary below. |
| Native formatting and files | A real response displayed a heading, list, fenced code, two-column table and link. The following file delivery showed a 32-by-32 PNG (99 bytes) and a text attachment (17 bytes). |
| Literal fallback | Native source contained raw mention-like strings. Slack displayed the literal label and inert plain text, with no active mention link. Entity-decoded plain-text block content matched the 53-character native source; the notification fallback contained neither raw control string. An earlier attempt emitted already-escaped source and is not counted as this proof. |
| Multipart reply | One native final response contained 16,799 characters in 160 numbered lines. Slack delivered two ordered body posts covering lines 001–114 and 115–160. Their rendered text, joined by the paragraph boundary, matched the entire native response; line 160 remained present. Source SHA-256: `10e357344e14c064edad191b1161383df12e922050af91c26a8948717a13f360`. Exact stored-chunk identity remains separately covered by deterministic tests. |
| Textual lifecycle guidance | Before correction, one actual app mention produced two identical notices. After carrying the existing logical request ID to the notice sender, a new actual app mention produced exactly one guidance reply; the environment remained running. The colocated regression also proves no lifecycle/model admission, identity reuse across message/app-mention forms and retries, and distinct identities for distinct owner messages. |

Focused commands and results:

```text
cargo fmt --all -- --check
cargo test --locked --offline -j 2 -p spacesuit-radio --lib native_settings -- --nocapture
cargo test --locked --offline -j 2 -p spacesuit-radio --lib final_ -- --nocapture
# Existing local Linux build image, with the same working source:
cargo test --locked --release -j 2 -p spacesuit-radio --lib hub::tests::text_lifecycle_requests_open_selection_without_admitting_a_mutation -- --exact
cargo build --locked --release -j 2 --package spacesuit-radio --bin spacesuit-radio-hub
```

Formatting, 13 native-Settings tests, nine tests matching `final_`, the single
Linux lifecycle-notice regression and the Linux Hub build passed. Windows
`cargo clippy --workspace --all-targets --all-features --locked --offline -j 2 -- -D warnings`
passed, followed by
`cargo test --workspace --all-features --locked --offline -j 2 --quiet`:
1,028 passed, zero failures and 19 existing opt-in ignores. The
`final_` filter includes one lifecycle test; the remaining eight exercise reply
formatting/delivery. Full package checks and final committed-source validation
are recorded with the correction PR.

**Open recovery defect:** two ordinary follow-ups were marked interrupted
after reconnect. Native inspection showed no turn for the first and a completed
turn for the second. A read-only native `thread/read` confirmed that the second
turn retains a `userMessage.clientId` exactly equal to its durable Radio command
ID. Current recovery does not use this proof when the turn/start reply was lost.
Later successful reruns do not explain or repair either earlier failure.

A bounded read-only probe using the existing SessionClient and the exact test
environment endpoint reproduced another concrete failure: after idle polls
consume all but one of the 1,024 connection responses, `app-server-send` accepts
a native read request, but the client refuses the response poll; the endpoint
also returns `SES_LIMIT` if that poll is attempted. Temporary method/error-only
diagnostics observed repeated capacity renewals during ordinary live use. This
establishes the failure mechanism, not the unavailable historical connection
counter for either original interruption. The proposed session simplification
and command-ID recovery require owner direction before their scope is added;
they are not implemented or claimed fixed here. E remains open on this defect.

## Fresh retry and cancellation verification (2026-09-24)

Checkpoint D exercises existing T009/T010 and TC-ACC-RADIO-003. Source checkout:
`8970d13a970e6a333f90da7279926fed67e3b3b6`. The initial pass adds qualification
evidence; the subsequent source pass below repairs the observed Git initializer.
Installed CLI and local Hub/Controller/base
images are the same artifacts identified in the B/C sections below. The venue
is native Windows with Docker Desktop and actual Slack Web in Chrome; physical
iPhone acceptance remains checkpoint F.

The existing disposable project was temporarily registered for Fresh with a
two-environment/one-running quota. The pre-existing template was preserved.
The fixture used the local base image, remote repository `branch:main`, host
authentication, default-allow networking, and no automatic Codex update.
Credentials and raw state were not retained in this report.

| Boundary | Direct observation |
|---|---|
| Worker absent; form opening and dismissal | New task defaulted to Fresh with no prompt field. Selecting the fixture showed unavailable guidance naming registration and worker. Cancel left zero environments, tasks, attachments, lifecycle jobs and outbox entries; the Controller retained only its two pre-existing creations. |
| Safe configuration failure | After registration, only the disposable YAML's schema version was deliberately made invalid. Actual Slack Create produced one retryable `failed` receipt on attempt 1 and visible Setup failed/Retry/Cancel guidance. No fixture container, Codex task or model turn existed. |
| Current configuration on exact retry | Restore the valid schema and change the fixture's registered `read-only` sandbox setting to `workspace-write`, without re-registering. Slack Retry retained the original creation, operation, environment and conversation, then reached `created` on attempt 2. Its independent container-local clone resolved main to `8970d13a970e6a333f90da7279926fed67e3b3b6`; the applied Codex configuration contained `workspace-write` and `on-request`. Registration remained generation 3. |
| Ready and first ordinary input | Before input, the Hub had one blank attachment and no thread; the new Codex sessions directory contained zero files. One actual Ready reply preceded the first ordinary message. That message wrote the independently verified marker and returned `CHECKPOINT-D-RETRY-READY`; the Hub then had one task. |
| Early input | A second Fresh conversation received an ordinary synthetic message while Starting. Slack explicitly rejected it as unsaved/unsent. After Ready, that environment still had no Codex session files and the Hub still had only the first task. This creation completed before the attempted cancellation, so it is not counted as cancellation proof; it was fully removed. |
| Cancellation after native dispatch | For the next creation, first observe its exact owned primary container and write a small sentinel there. Actual Slack Cancel returned `reconciliation-required` while launch was in progress. Completion recorded `created` with `cancellationRequested: true`; Slack settled to Creation cancelled and disclosed retained resources. The original container and sentinel remained, with zero Codex session files and no additional Hub task or blank attachment. Hub admin health responded in 0.193 seconds during provisioning. |

Focused current Windows checks:

```text
cargo test -p spacesuit-cli --all-features --locked -j 2 commands::fresh::tests::
  6 passed
cargo test -p spacesuit-core --all-features --locked -j 2 runtime_control::controller::tests::fresh_
  9 passed
cargo test -p spacesuit-radio --all-features --locked -j 2 creation_
  19 passed
```

These existing regressions cover current-YAML retry and running-registration
behavior, durable claims and recovery, before-claim cancellation, quota and
revocation, exact duplicate/conflicting actions, Ready publication/readback,
early-input filtering, and cancellation reservation cleanup. They remain
deterministic evidence, distinct from the live observations above. The Unix-only
`uncertain_fresh_observation_recovers_completion_without_another_attempt` filter
ran zero tests on Windows and is not counted; its executed Linux regression and
native recovery are recorded in the September 20 section.

All three created environments were removed through public `spacesuit remove
--project <fixture> --session <exact-instance> --yes --format json`. One removal
reported concurrent environment-state ownership; an identical retry exited 0.
The original competing operation was not identified. All removals ended with
empty resource lists. The temporary worker was stopped only after settlement
and cleanup. Its template was removed from the protected local registration,
and ordinary `radio fresh register` republished the unchanged original template
at forward generation 4. All ten pre-existing containers retained their IDs,
images, states, ports and networks. Hub environment/task/attachment/outbox counts
returned to zero, and Controller inventory returned to its original one
environment/profile. The small project fixture remains for subsequent checks.

The subsequent source-override pass registered the same fixture at forward
generation 5. A default-deny Fresh launch selecting PR 136 reached Ready at its
exact head `6543a074cd6c4839145e817d6e05a1ed94c1b9f6`, created no Codex session
before input, and returned that commit in its first ordinary Slack reply. An
undeclared `example.com` request failed DNS resolution; this is a bounded DNS
denial observation, not the complete network-containment matrix. The environment
was stopped and retained for cleanup.

A subsequent explicit non-default branch override, with current YAML changed
to default-allow/read-only without re-registration, failed twice before primary
container creation. Both attempts preserved one creation identity and reported
`uncertain`. Read-only inspection of its owned staging volume proved exact HEAD
`bcffd20393768aea7686a5f39550c192330fe85c` on the selected branch, while
`remote.origin.fetch` covered only `main`. The attempted upstream setup returned
Git exit 128: its remote-tracking ref was not recognized as a branch.

The bounded initializer repair selects the resolved branch at clone time,
preserving selected depth and the subsequent exact-commit check. The existing
native SSH acquisition regression now uses depth one and checks actual HEAD,
attached branch, origin upstream and shallow state. With real Docker and the
same non-default remote branch, this test failed before the repair and passed
after it; its owned container, volumes and network were removed.

Native release CLI `255900fc4520ad8d4ec55d511d37121bd34f2550` then retried the
original Slack creation. Attempt 3 reached Ready with the same creation,
environment and conversation, exact commit `bcffd20393768aea7686a5f39550c192330fe85c`,
the selected branch and its ordinary origin upstream. Current YAML's
`read-only` setting was applied without re-registration. There were zero Codex
session files before input; the first later ordinary Slack message returned
`CHECKPOINT-D-BRANCH-READY` with the independently verified Git values. Both
this environment and the retained PR-source environment were fully removed
through the public command, each exiting 0 with no remaining resources.

The remaining source cells also pass with this candidate and unchanged
generation 5 registration. An explicit Slack `main` override ignored the
fixture YAML's non-default branch and cloned exact main commit
`8970d13a970e6a333f90da7279926fed67e3b3b6`. Removing the configured ref and choosing
Use spacesuit.yaml at launch likewise resolved the repository default `main`
to that commit. Both reached Slack Ready with attached `main`, `origin/main`
upstream and zero Codex session files before any input.

Both final environments were removed through the public command with exit 0
and empty remaining-resource lists. The owned worker was stopped after all
claims settled. The exact original template was restored locally and published
at forward generation 6; no checkpoint template remains. All ten original
containers retain their IDs, images, states, ports and networks. The fixture
owns no containers, volumes or networks; Hub environment/task/attachment/outbox
and pending-cleanup counts are zero; Controller inventory is its original one
environment/profile with no pending Fresh claim. The small fixture remains for
E/G. The ordinary installed CLI is unchanged; candidate installation is I.

Validation of source `255900fc4520`: Windows formatting, strict workspace
Clippy, 1,028 tests and the native release build pass. Both Apple Silicon and
Intel jobs in [Mac CI run 35954875542]([historical workflow run])
pass formatting, strict Clippy and 1,130 tests each, with 19 existing opt-in
ignores on every host. The existing `new_task_` filter also passes 11 tests for
source selection and form bounds. Full trusted specification validation passed
before implementation at `30bc12f9b6b0547e44e4e096f07625f4dd8e1498`.
Physical mobile remains owner-deferred checkpoint F; no aggregate gate is
accepted by this increment.

## Lifecycle interruption and retry verification (2026-09-24)

Owning task: T007 and WP-021 Scenario 7; test intent: TC-ACC-RADIO-003,
TC-ACC-HOST-CONTROL-001 and TC-INT-RADIO-001. Source checkout:
`f2eeac89aee2949bf6d023fcb77ab893eba87bf0`, with no product changes.
The existing Windows installation ran CLI `b7deeaffc19e`, Docker Desktop
Engine/CLI 29.8.0, Compose 5.5.1 and container Codex 0.153.2. Local image IDs:

- Hub: `sha256:1690ccfa5fc5fdd806446edcc0688fe7ccf2357424e37417c2d3e8263c3de800`
  (source `4400cab5e8b30478a3c44d2014701a6b0d979844`).
- Controller: `sha256:16739e22a46bf8040e1e1f93006cade618d21d6e84fd98381f360dba03ce6c6d`
  (source `ac4afe833d195fda721a50983a5405f74914c7d2`).
- Development: `sha256:3553e3305334b178251eb7f3347704b213583d7d718cca83a72b2c49a0245c97`.

One disposable default-allow project used normal launch and the existing Slack
provider. Credentials stayed in process environment references. Its first
image-only Compose fixture was incomplete; restoring the normal generated
Compose shape allowed the same launch to recover. That setup error is not a
product-failure claim. No image build, pull, service replacement or production
test hook was needed.

| Boundary exercised | Direct observation and recovery |
|---|---|
| Native caller exits after durable route unavailability, before worker acknowledgement | A single existing `admin mark-environment-unavailable` request returned `HUB_BUSY`; the caller exited without compute mutation. The route was durably unavailable, while the same container, start time and Codex task remained. A fresh public `spacesuit stop --project <project> --format json` and retained launch succeeded; a new Slack request in that exact task returned `CHECKPOINT-B-RETRY-1`. |
| Native caller exits after worker quiescence, before compute mutation | The same admin request reached its existing successful acknowledgement; the caller exited while the original container was still running. Fresh public stop/relaunch succeeded, preserving the container, Codex task and one-line workspace marker. The same Slack task returned `CHECKPOINT-B-RETRY-2`. |
| Remote retained Stop during active Codex work | After independent observation of a start marker and an unfinished 300-second command, the owner-authorized test selected the exact environment's Mission Control Stop action. Slack delivered the official interrupted-turn result, and the Controller receipt reported `stopped-retained`. Docker confirmed the original container stopped; its start marker existed and finish marker did not. Normal retained launch restored that container/task with Radio and Controller ready. A fresh Slack check returned `CHECKPOINT-B-STOP-RECOVERED`, verifying the original marker remained one line and the interrupted command had not finished or replayed. |
| Native SSH cleanup fails after runtime and shared-registration retirement | Holding only the fixture's generated `.conf` file open with Windows read/write sharing prevented its deletion. Public full removal returned exit 2 and explicit registration-cleanup-pending guidance. The target container/network were absent, Hub environment/task/attachment records were empty, and native state was `absent` with no resources. Releasing the handle and repeating the identical public remove returned exit 0. |

Final inspection confirmed the exact Controller registration/profile, generated
SSH alias, owned Desktop setup declaration, native state/journal, container and
network were absent. All ten pre-existing containers retained their original
identity, image, state, ports and networks. The installation Hub/Controller and
unrelated registrations remained. No paused process or held file handle was
left behind. The small local project fixture is retained for checkpoint C.

Current-checkout durable-boundary regressions passed:

```text
cargo test -p spacesuit-cli --all-features --locked -j 2 absent_cleanup
cargo test -p spacesuit-provider-docker --all-features --locked -j 2 local_unregistration_resumes_after_backend_commit
cargo test -p spacesuit-core --all-features --locked -j 2 delete_completion_survives_each_durable_cleanup_boundary
```

These produced 2, 1 and 1 passing tests respectively. They cover native staged
state/operation-record finalization, backend commit before Controller retirement
with unrelated registrations preserved, and four durable delete boundaries.
The existing Hub SSH/artifact reopen and authoritative-drain tests also passed
in the native Mac suites recorded with PR #133. Their bodies were inspected
against these cutpoints. Together with the earlier paused-Hub full-removal
retry, this closes B's named boundaries. The new live interruptions abandon the
native caller; Hub process-loss evidence remains the separately recorded
real-store/worker reopen and physical Mac restart results.

During setup, a textual `@Spacesuit stop` request produced the same Mission
Control guidance twice. It did not create a lifecycle job or stop compute.
That observed response-duplication defect remains for checkpoint E's Slack
response verification. No aggregate G8R/G10 verdict, phone acceptance,
archived/deleted-task Stop or checkpoint C result is claimed here.

## Empty Hub and absent-route verification (2026-09-24)

Owning task: T007. Test intent: TC-ACC-RADIO-003 step 9,
TC-INT-RADIO-001 step 6 and TC-ACC-HOST-CONTROL-001 step 4. Checkout:
`1f54fbf2bc4e485d1ddbd6df3354a8daf71f8fb5`; installed artifacts and the single
disposable project are unchanged from checkpoint B above. No product code,
test hook, image, process or dependency was added.

- After the final environment was removed, the surviving Hub reported ready
  and enabled, with one provider, three project registrations and zero
  environments, tasks, attachments or outbox entries. A new Projects action
  in Slack App Home completed through live ingress and displayed all three
  projects with zero environments.
- `spacesuit launch --project <fixture-root> --format json` returned ready,
  with Radio and Controller ready at environment/app-server generation 1.
  A new Slack root requested one workspace write. It returned
  `CHECKPOINT-C-READY`; independent container inspection found the exact
  `checkpoint-c` marker. Old deleted tasks were not reused.
- To exercise an absent route with a retained Controller profile, the existing
  Hub admin operations marked only the fixture unavailable, awaited worker
  acknowledgement and unregistered its exact route/credential. Inspection
  proved that the Controller's environment and profile records remained
  identical, and the same container stayed running with its original start
  time. Direct unregister of an available route had correctly rejected without
  mutation before that required quiescence sequence.
- Normal `spacesuit remove --project <project> --yes --format json` then
  returned exit 0 with no remaining resources. The exact container, Controller
  environment/profile, Hub route/task/attachment/outbox, generated SSH alias,
  native state and journal records were absent. Other Controller profile/environment/receipt
  records, provider registrations, other project records and the notification
  revision were equal before and after. All ten pre-existing containers retained
  their identities, images, states, ports and networks. The Hub stayed ready
  with zero environments.

Zero idle downstream calls are proved by the existing
`live_idle_steps_do_no_downstream_work_and_keep_accepting_provider_events`
regression: sixteen actual live-loop steps with an unavailable retained route
and sixteen after its final removal, with deadlines forced due, make zero HTTP,
agent-session or Controller calls; both states still answer Ping with Pong.
The pushed Home positive control makes its first projection HTTP request and
one explicitly requested Fresh-host capability check. These are demanded
operations, distinct from idle polling. This test's source is byte-identical
to the native Mac checkout `9307575` that passed both full suites in PR #133.
The live Slack observations above supply the previously missing real-provider
empty-Hub, relaunch and absent-route removal sequence; no live network trace
or arbitrary-duration zero-call measurement is claimed.

Current-checkout command:
`cargo test -p spacesuit-cli --all-features --locked -j 2 remote_restart_removal_uses_the_retained_credential_even_when_the_route_is_absent`
passed one test, covering retained credential selection with both a present and
absent route. The small fixture definition/channel remains for later Slack
acceptance, with no test environment left running. Checkpoint C is complete;
this does not complete T007 or grant an aggregate release verdict.

## Previously delivered behavior

- One unprivileged installation-scoped Radio Hub serves two projects and
  several exact Codex threads. The Hub has no runtime-engine authority or
  project mount.
- Existing environments support natural Slack roots and replies, New, Fork,
  Resume, Archive, Delete, Status, model and effort selection, Steer,
  Interrupt, textual controls, literal slash-looking prompts, attachments,
  bounded progress, and per-project notifications.
- Mission Control App Home shows concise project, environment, thread,
  lifecycle, health, and notification facts with working drill-down and return
  navigation.
- The optional Runtime Controller can observe, retained-stop, and restart only
  exact locally registered existing environments. Disabled mode removes that
  authority. Remote environment creation remains deferred.
- CLI, Desktop, Remote, and Radio can attach to the same authoritative
  app-server and exact Codex thread without a client-presence admission lock.
  Reconnect continues the exact thread without replay.
- Normal network mode retains explicitly configured raw host-engine access.
  Strong mode rejects raw host-engine access before mutation while retaining
  the configured model endpoint and private Hub route.
- Hub recreation restores only exact ownership-verified project-control
  attachments. A partial restoration remains pending and retries on the next
  unchanged ensure; absent stale records cannot permanently trap launch.

## Previously recorded direct qualification

- Windows 10 Docker Desktop plus Slack Socket Mode: one Hub, two project
  channels, four registered environments, and five active Mission Control
  threads passed natural routing, isolation, thread operations, status,
  catalog controls, notifications, lifecycle, Hub restart, Controller
  disable/enable, retained restart, and no-replay recovery.
- After rebuilding and recreating the final Hub and Controller images, Slack
  returned the exact retained Project B Codex thread and App Home again showed
  both projects, four environments, and five active threads.
- The owner directly proved Desktop and CLI same-thread continuation,
  reconnect, relaunch, disconnected-update visibility, and Radio handoff. The
  Remote client reached the same connection without a required prior
  disconnect.
- Windows full workspace validation: 614 passed, 0 failed, 13 intentionally
  ignored venue-dependent tests. Formatting and strict all-target/all-feature
  Clippy pass.
- Final Linux affected-package validation in a disposable Rust container: 405
  passed, 0 failed, 13 intentionally ignored venue-dependent tests.
- `./bin/spec-tools validate`, diff hygiene, secret-shape scanning, and prohibited
  reference scanning pass.
- Signed source revision:
  `9ab1d51738ec89544f04f2f8e96a4a87beb6e844`.
- Independently verified Windows AMD64 package:
  `sha256:2562a6913ea105964cd15781bf69542425730637adad6c520b4842ce1baa86bb`.
- Final local images are `spacesuit-radio-hub:latest` and
  `spacesuit-runtime-controller:latest`; no image was pushed.

## Bounded direct Remote pairing follow-up, 2026-09-04

- The owner authorized the bounded pairing PR while deferring actual phone
  acceptance. Live CLI enrollment and code issuance, first-launch offer,
  retained authentication, private Slack pairing, and ordinary Slack turns
  before and after automatic session renewal passed. The app-server process
  and exact Codex thread remained the same across that renewal.
- Slack showed the fresh code only to the requesting owner with its upstream
  600-second expiry. Provider history, Hub state/outbox, per-thread state,
  app-server conversation, and Hub logs contained no pairing notice/content.
  Earlier pairing controls were skipped during retained reconciliation.
- The live run found and repaired connection-local replay capacity exhaustion
  through existing consumer reconnect/reconciliation, preserving hard limits
  and never replaying a command. Interrupted pairing now produces a sanitized
  private failure notice after owner/route reauthorization.
- Windows all-target/all-feature workspace tests: 719 passed, 13 existing
  ignored. Linux agent-session and Radio tests: 293 passed, one existing
  ignored. Strict Clippy, formatting, Windows release CLI build, and official
  Hub release image build passed. Exact commands and bounded live evidence
  are in `docs/project/remote-pairing-plan.md`.
- The separately reviewed trust repair merged in PR #77. All focused
  specification gates pass after adding the accepted pairing file ownership
  and removing two CLI angle-bracket metavariables that the placeholder check
  rejected. The final full trusted bootstrap passed with validator exit code 0
  against base `9ebcb3ab4581d9160faaabe082edbba9e976e12a`, candidate
  `70fe5ffe7cf2147e96e07d4d2a4d6ccb3aba0201`, and enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
  The bounded pairing change then merged in PR #76. This validation result
  establishes no additional live acceptance cell.
- This 2026-09-04 follow-up did not accept G8R, G10, or G9. Actual phone
  pairing, phone/CLI/Slack handoff, retained phone reconnect, and live
  strong-network phone behavior were then owner-deferred and unproved.

## Normal-network owner-observed iPhone acceptance, 2026-09-05

- Supported retained launch reported the exact environment ready at
  environment generation 1 and app-server process generation 2 with pinned
  Codex `0.153.2`. After fresh CLI pairing-code issuance, Remote status reported
  connected. The owner confirmed physical iPhone pairing and visibility of
  the existing retained conversation.
- With Codex Desktop fully quit and Docker running, the owner sent a fresh
  harmless prompt from the iPhone and confirmed its completed response. This
  passes direct phone pairing, retained-conversation visibility, and a real
  direct phone turn with Desktop closed for this sequence under
  `TC-ACC-RADIO-003` step 8.
- Supported local launch with native-client attachment resumed the exact
  retained thread. Official CLI `0.153.4` displayed the earlier phone exchange
  and completed a new CLI turn. While that CLI remained attached, a real
  Slack reply in the existing thread completed and appeared live in the CLI.
  Slack also displayed the completed phone, CLI, and Slack exchanges.
  Independent process inspection found the app-server process unchanged;
  the additional native-client proxy did not replace it. The owner then left
  and reopened the iPhone conversation and confirmed all three exchanges
  appeared exactly once. Phone/CLI/Slack handoff passes for this sequence.
- The task's native CLI quit normally with exit 0. With Spacesuit CLI revision
  `4165efc4014286f06776a1e0232507f40fdf9f89`,
  `spacesuit stop --session remote-pair-test --format json` and
  `spacesuit launch --session remote-pair-test --format json` each returned
  exit 0. Launch used no pairing option or fresh code and restored readiness
  for the same environment at generation 1 with app-server process generation
  3 and pinned Codex `0.153.2`. Remote status reported connected and fresh Hub
  inspection found the same environment and retained Codex thread active.
  The owner reopened that conversation on the iPhone without re-pairing,
  confirmed the earlier history remained, and completed a fresh phone turn.
  Retained phone reconnect and post-restart phone operation pass for this
  sequence.
- The owner also sent a real reply from the native Slack app on the physical
  iPhone and confirmed an answer and a visible mention. This passes the
  native Slack thread reply and visible-mention observation only; mobile push
  notification delivery was not verified.
- App Home's Open thread action opened thread details without a conversation
  link or reply composer. The owner reached the original Slack conversation
  through search to complete the reply above. Direct App Home-to-conversation
  navigation therefore failed; that workaround did not pass the complete
  task-card/App Home visual journey. The subsequent repair below is verified
  in the browser, with the native iPhone direct-link retest still pending.
- The current configuration and policy establish default-allow network mode.
  These observations therefore establish normal-network phone acceptance
  only. Required strong-network relay egress with unrelated access denied and
  physical iPhone Slack task-card/App Home usability remain pending. These
  bounded observations do not complete T008 or accept G8R, G10, or G9. No
  pairing code, prompt text, opaque thread identifier, or raw transcript is
  retained here.

## App Home conversation-navigation repair, 2026-09-05

- The repair changes the existing Radio Hub, Mission Control, and Slack
  transport implementation. After
  `spacesuit radio ensure --image spacesuit-radio-hub:wp021-conversation`, the
  deployed Hub was healthy. In the live browser, thread Details followed by
  Open conversation opened the original retained Slack thread and its reply
  composer. The browser also displayed the owner's earlier phone reply result
  and mention. A fresh prompt submitted after following that path completed
  with the expected reply and owner mention in the original thread. The missing
  navigation path and subsequent reply flow are repaired in code and verified
  in the browser; physical iPhone direct-link retest and complete visual
  acceptance remain pending.
- The repair source committed as `4a4001ec4e1ca0161b06a14a2539bf9e11b76ca7`
  passed workspace suites of 731 tests on Windows and 786
  on Linux, each with 13 existing ignores; the Linux Radio suite passed 277
  tests with one existing ignore. Strict workspace Clippy passed on both
  hosts, as did formatting, the Windows release workspace build, and the
  official Hub Docker release build. Correcting the Linux runner's cache
  mount to `/review-target` resolved a stale test-setup path; no source
  regression was found. Trusted preimplementation validation passed at
  `4165efc4014286f06776a1e0232507f40fdf9f89`. The later
  `6a9518f2a9605f0e6a791679b99420fd6ccbfb43` changes only a test comment to use
  the canonical requirement reference; no functional code changed.
- Final trusted external bootstrap passed at exact HEAD
  `6a9518f2a9605f0e6a791679b99420fd6ccbfb43` against base
  `9ebcb3ab4581d9160faaabe082edbba9e976e12a`, with enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`,
  validator exit code 0, and elapsed time 273,221 ms. PR #78 is pushed, open,
  and clean at that head. The earlier exact-commit receipts below retain their
  dated scope. These checks accept no aggregate gate and establish no
  additional lifecycle or strong-network cell.

## Current retained recovery and bounded stalled-I/O evidence

- The missing-process recovery fix at CLI revision
  `654003518c8c8915964bfd8dbf799a8674b83510` restored the older default
  environment through supported local launch, preserving its retained data.
  A real Slack request and response then
  passed. A separate task-owned environment also completed retained stop and
  relaunch, preserving its exact Codex thread and subsequent Slack access.
- A later remote Slack stop of that exact task-owned environment succeeded:
  its container exited, the route became unavailable, the thread remained
  retained, and the original project default was unchanged. Remote Slack
  restart then advanced environment generation 1 to 2 and app-server process
  generation 2 to 3, restored route availability, and preserved the exact
  thread and project default.
- With CLI candidate `a493a674a4d0d0dc163e3a14360fa949b6f2b62c`, a supported
  local launch of the healthy test environment reused process generation 3.
  A bare Docker restart then left no Codex process. Local launch restored
  process generation 4 at environment generation 2, made the route and
  Controller registration ready, and preserved the exact retained thread.
  A fresh real Slack request and bot response passed in that same thread
  after recovery. These observations do not establish worker-quiescence
  ordering or every required restart/failure cell.
- At the same candidate, `spacesuit remove --dry-run` selected four runtime
  resources for the exact task-owned environment. With the Hub deliberately
  paused, `spacesuit remove --yes` returned exit 2 with shared cleanup pending;
  independent inspection found an `Absent` local record with zero runtime
  resources and the Controller environment/profile already removed. An early
  retry before Hub health recovered also returned exit 2. Once the Hub was
  healthy, the identical removal returned exit 0 and finalized cleanup.
  Independent final inspection found the container, two volumes, network,
  local record, Hub route/profile/thread/attachments/lifecycle jobs, and
  environment SSH credential directory absent. Bounded artifact directories
  decreased from six to three, matching the three owned by the removed test
  attachment; the outbox was empty. Both pre-existing environments retained
  their available routes, SSH identities, process generations, Controller and
  Docker registrations, and the original project default. Unrelated route
  and profile metadata also remained unchanged across the interrupted retry.
  Fault setup was removed and no container remained paused. This establishes
  one direct interruption/retry removal cell. The separate deterministic
  route-absent retained-profile evidence below covers another bounded case.
- CLI and Controller revision
  `07b9d318e8496845bc46b40ee769d5466e75e78f` repaired rejection of a legitimate
  official short proxy invocation. After supported
  `spacesuit radio remote-lifecycle enable --image spacesuit-runtime-controller:wp021-recovery`,
  `spacesuit launch --session default --format json` succeeded with Radio and
  Controller ready at unchanged environment generation 1 and app-server
  generation 2. The exact Controller registration, both existing compute
  start times, and the live listener and connected official proxy processes
  were unchanged. A fresh Slack request and bot response then passed in the
  same default-environment thread. This proves healthy launch with that
  connected official client; no process restart was needed.
- Live stalled-I/O checks used the Hub from merged PR #76, revision
  `7a8d597f47cadd2baca59b18059c4a551e66ce10`. Each sample timed
  `docker exec spacesuit-radio-hub spacesuit-radio-hub admin status` and a
  separate `set-default-environment` admin request with its JSON body on stdin.
  The requested project default was independently read back from durable Hub
  state. Timings include Docker exec overhead and exclude state readback.
  The original default was restored after each fault check.

| Deliberately stalled boundary | Samples | Status wall time | Durable mutation wall time | Bound on the observation |
|---|---:|---:|---:|---|
| Provider HTTPS egress blocked by a task-owned firewall rule | 12 | 162–187 ms | 175–189 ms | The rule counted 34 blocked packets / 16,358 bytes. |
| Runtime Controller paused | 12 | 164–183 ms | 172–202 ms | App Home reported the Controller unavailable. |
| Entire test environment paused | 3 | 168–180 ms | 181–182 ms | Includes loss of the environment session transport. |
| App-server paused while a Slack turn was submitted | 14 | 169–341 ms | 177–350 ms | Process state remained `Tsl` before `CONT`. After resume, Radio reported the interrupted turn as uncertain without replay. A subsequent explicit ordinary turn succeeded in the exact retained thread. |

These observations prove continued local Hub reads and durable writes during
the stated faults. They do not by themselves prove worker-quiescence ordering,
zero idle downstream calls, every removal/retry boundary, or every
required active-request stall. The active app-server check supersedes the
earlier 12-sample pause with no submitted request. It paused and resumed the
same process; no physical app-server restart was performed or claimed. The
interrupted request did not produce its requested reply, while the fresh
explicit follow-up did.

## Deterministic idle and cleanup recovery evidence

- Revision `57ec65cdad9c02c214b2e07766bfb3f68fc3fb89` exercises actual
  `HubLiveSlack::step` calls with decoded local Socket Mode frames. Sixteen
  steps with a retained unavailable route and sixteen with an empty
  environment/profile registry produce zero HTTP calls, agent-session opens,
  Controller connections, jobs, or probes, with unchanged durable state.
  Deadlines are made due on each step. Both cases still answer Ping with
  Pong. In the empty-registry case, an authorized App Home push is decoded and
  acknowledged and causes the first HTTP attempt as a positive control. This
  proves the deterministic idle cell; it does not claim a live empty registry
  or successful App Home rendering without an environment.
- Revision `8d852a70b2544ae41c664010ef42fe5a8ac583a9` adds two actual-disk
  reopen regressions. In the route-absent retained-profile case, wrong
  credential/project requests reject without mutation; a crash after exact
  SSH deletion but before final metadata commit reopens and the identical
  unregister converges, preserving the complete unrelated state and SSH
  bytes. In the artifact-failure case, a task-owned content-key symlink
  triggers fail-closed cleanup after one artifact is removed; durable pending
  cleanup survives reopen and fences rebind. Removing only that fixture link
  allows exact retry and repeated reopen/retry to converge while preserving
  unrelated state, artifact, key, and SSH bytes. All six focused unregister
  tests and strict Radio Clippy pass. These tests strengthen specific durable
  boundaries without adding a production hook, service, or store.
- Revision `5c06f0554c0c42121c49b61c5403d26fc28037ab` strengthens the Controller
  cleanup test at the real backend-store commit before Controller retirement.
  Reopening all stores preserves the pending exact registration; stale and
  foreign requests reject with all three durable files byte-for-byte
  unchanged. Exact retry retires the target environment, profile, and receipt;
  another reopen/retry is a byte-for-byte no-op. Unrelated registrations and
  receipts remain intact, and cleanup makes no Docker lifecycle calls.
  Nineteen focused Controller tests and strict Clippy pass.

Windows candidate `a493a674a4d0d0dc163e3a14360fa949b6f2b62c` passed
`cargo test --workspace --all-targets --all-features`: 728 passed, 13 existing
ignored. Strict all-target/all-feature Clippy, formatting, and the release
workspace build passed. At the same source revision, Linux
`cargo test --offline --workspace --all-targets --all-features --quiet`
passed 778 tests with 13 existing ignores, and
`cargo clippy --offline --workspace --all-targets --all-features -- -D warnings`
passed. The Linux run used the existing
`spacesuit-radio-build:pairing-review` image in a disposable container with
Rust `1.94.1-x86_64-unknown-linux-gnu`, the repository mounted read-only, the
existing build cache, and a 64 MiB temporary core-test target mount.
`cargo fetch --locked` and `rustup component add clippy` prepared only that
disposable test container.

Earlier recovery validation, 2026-09-05, is recorded with its exact revision scope:

- Windows full all-target/all-feature workspace tests at exact candidate
  `4165efc4014286f06776a1e0232507f40fdf9f89`: 729 passed, 13 existing ignored.
  Formatting, strict all-target/all-feature workspace Clippy, and the release
  workspace build pass at that candidate.
- Linux full all-target/all-feature workspace tests at exact candidate
  `4165efc4014286f06776a1e0232507f40fdf9f89`: 782 passed, 13 existing ignored;
  strict workspace Clippy passes using the disposable-container workflow
  above.
- The full trusted bootstrap passed with validator exit code 0 in 290,163 ms
  against base `9ebcb3ab4581d9160faaabe082edbba9e976e12a`, exact candidate
  `4165efc4014286f06776a1e0232507f40fdf9f89`, anchor generation 1, and enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
- The rebuilt Windows release `spacesuit.exe` is 17,203,712 bytes with
  `sha256:ae1776a5b7a321a41115550d7c95099e3818ff33f062ad2663dce994a4dc3acd`.
  The deployed Controller image `spacesuit-runtime-controller:wp021-recovery`
  uses `07b9d318e8496845bc46b40ee769d5466e75e78f`, which contains all production
  fixes; subsequent changes are tests and documentation only. The connected
  official-client launch and Slack exchange use that CLI/Controller revision.
  The live stalled-I/O Hub checks retain their earlier revision scope above.

These successful checks do not assert complete candidate lifecycle
qualification or an aggregate gate verdict.

On 2026-09-05, focused schema, trace, clarification, semantic, and report-format
checks passed after the evidence wording correction. The source HEAD remained
`7c8f85bd8b184a231f40ba16770a11d26e5e3caa`. A new documented trusted bootstrap
invocation extracted the exact accepted base successfully but was rejected
before validation with `git-executable-path-unreadable` at the `arguments`
stage under that restricted session. Its temporary files were removed.
After access was restored, full trusted validation passed in 282,775 ms with
validator exit code 0 at the same HEAD, accepted base, and enforcement root,
including the current local specification and test inputs. The initial
permission rejection is resolved; the earlier receipt retains its own scope.

Commit `4165efc4014286f06776a1e0232507f40fdf9f89` adds only the 208-line test in
`crates/spacesuit-radio/src/hub.rs`,
`live_worker_reobserves_retained_route_fence_after_owner_restart`. On Linux,
one focused test passed in 0.37 seconds, the complete Radio suite
passed 273 tests with one existing ignore, and strict Radio Clippy passed.
The run used the existing read-only repository/container workflow and
Rust `1.94.1-x86_64-unknown-linux-gnu` described above. Exact commands were:

```text
cargo test --offline -p spacesuit-radio --all-targets --all-features hub::tests::live_worker_reobserves_retained_route_fence_after_owner_restart -- --exact --nocapture
cargo test --offline -p spacesuit-radio --all-targets --all-features --quiet
rustup component add clippy
cargo clippy --offline -p spacesuit-radio --all-targets --all-features -- -D warnings
```

This test exercises the actual `run_live_worker`, owner channels, and
`HubRuntime` disk reopen before and after worker observation of the retained
route fence. It proves renewed worker observation and retention of the exact
route, thread, attachment, profile, and unrelated environment across owner
loss. Radio is disabled in this fixture, so it does not prove active-session
drain or compute ordering. Formatting and native `cargo check` also passed,
but the Unix configuration excludes this test on Windows. The earlier
cross-toolchain and Docker permission failures were followed by the successful
Linux container run; no source repair was needed. At the exact new commit,
`cargo test --workspace --all-targets --all-features` passed 729 tests on
Windows with 13 existing ignores; the corresponding offline Linux workspace
suite passed 782 tests with 13 existing ignores, and strict all-target/all-
feature workspace Clippy passed on Linux. This commit is pushed in PR #78.
All remaining live cells stay open.

The bounded recovery follow-up is open for review in
[PR #78](https://github.com/spacesuitdev/spacesuit/pull/78). Its verified head is
`6a9518f2a9605f0e6a791679b99420fd6ccbfb43`; GitHub reports the open
change as clean. This records review state, not a merge or gate acceptance.
The additional combined live crash-injection script was rejected by policy
before execution; the response stated only "blocked by policy." No fault was
applied. The live crash cutpoints after durable route unavailability but before
active worker observation, and after actual worker quiescence but before
subsequent compute mutation, therefore remain unproved.

Normal supported stop/relaunch of a second task-owned environment passed with
CLI `7c8f85bd8b184a231f40ba16770a11d26e5e3caa` and Controller
`07b9d318e8496845bc46b40ee769d5466e75e78f`. Stop returned exit 0 at environment
generation 1. Independent inspection found compute stopped, its Hub route
unavailable with the lifecycle profile retained, its Controller registration
retired, and the original project default preserved. Local launch then restored
Radio and Controller readiness at environment generation 1 and app-server
generation 2. A fresh Slack request and bot response passed in the exact
retained Codex thread. This successful normal sequence does not prove either
rejected crash-injection cutpoint. Full removal of this second fixture then
returned exit 0. Independent inspection found its exact container, workspace
and Codex volumes, network, local record, Hub route/profile/threads/attachments/
lifecycle jobs, and Controller/Docker registrations absent. Remaining Hub SSH
directories exactly matched the two surviving routes' credential references;
both routes were available, the original default was preserved, and the Hub
and Controller were healthy. No other task-owned compute remained.

A third disposable environment completed ready launch at environment and
app-server generation 1, followed by a real Slack root request and response.
Automatic approval review again rejected the combined fault-injection script
before execution, stating only "blocked by policy"; no process suspension,
CLI interruption, or fault-test Slack message occurred. Supported normal stop
returned exit 0, removal preview selected four exact resources, and full
removal returned exit 0. Independent inspection found the target container,
two volumes, network, local record, Hub route/profile/thread/attachments/jobs,
and Controller/Docker registrations absent. Remaining SSH directories exactly
matched the two pre-existing routes, which remained available; the original
default was preserved and the Hub and Controller were healthy. This adds
normal lifecycle and cleanup evidence only. Both live crash cutpoints remain
unverified, as do the live empty-registry and route-absent retained-profile
variants identified above.

## Current Home and task-navigation implementation (2026-09-05)

Commit `a1e40a1a83603e492333dda7f90d5ca1019c8b42` implements the bounded
Home amendment under FR-RADIO-008/SPEC-RADIO-003/TC-ACC-RADIO-003. Needs you
is the initial view; All work and Projects retain complete bounded navigation.
Compact Task rows show objective, project/environment, meaningful state,
activity age and the exact authorized conversation link when available.
Unavailable links expose Details and an explicit retry. Only requested visible
pages resolve links, under a shared five-second HTTP budget; idle refresh does
not perform lookups. Shared task projections own attention, ordering and cursor
validation, while Slack owns native rendering and link retrieval.

Pending requests take precedence over Working. Reply ready represents a
successful turn; Goal complete requires the separate authoritative goal fact.
Restart tests cover typed retained history, same-turn terminal events received
during resume, a successor turn and explicitly empty history without stale
completion resurrection or duplicate terminal delivery. Tests also cover page
bounds, stale ordering, exact authorized attachments, provider backoff and
expired controls remaining descriptive without becoming response authority.

Changed tracked files: `driver.rs`, `hub.rs`, `mission_control.rs`,
`slack_transport.rs`, and `state.rs` in `crates/spacesuit-radio/src/`, plus
`docs/concepts/mission-control.md` and `docs/guides/radio-and-slack.md`.
Canonical amendments remain ignored under `spec/README.md`.

Validation on the final source before this commit:

- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows pass, 733 passed and 13 existing ignores.
- `docker exec -w /review spacesuit-wp021-home-linux-20260906 cargo test
  --offline --workspace --all-targets --all-features --quiet`: Linux pass,
  800 passed and 13 existing ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  and the same offline command in the Linux container: pass.
- `cargo fmt --all --check` and `git diff --check`: pass.
- The stalled-loopback permalink regression passed in 0.16 seconds with a
  150 ms request budget and a 30-second agent default; it performs no Slack
  request and forwards no proxy traffic.
- Full trusted specification tooling validation passed before implementation. Its first
  post-implementation run failed because the temporary branch slug did not
  exactly name the ignored canonical bundle. Restoring the canonical WP-021
  branch made focused front-door and workflow-policy checks pass without a
  policy change. The final trusted bootstrap passed at
  `a1e40a1a83603e492333dda7f90d5ca1019c8b42`, with bootstrap and validator
  exit 0 in 296,408 ms, base
  `9ebcb3ab4581d9160faaabe082edbba9e976e12a`, anchor generation 1, and
  unchanged enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

The disposable Linux test container was removed after its exact task-owned
identity was verified; no product runtime or environment was removed.

This is source and deterministic-test evidence. The installed Hub image and
live Slack Home have not been updated for this increment, and native Slack
Web/iPhone visual and interaction proof remains open. At this commit, direct
Home Answer/Review, full response reading, the shared next-turn response
preference, notification settings and the proposed Fresh/Reuse and environment
deletion journeys were incomplete. The later increment below implements direct
Home Answer/Review. No aggregate gate or full-interface completion is claimed.

## Direct Home pending-request implementation (2026-09-05)

Commit `f0948d7917d58d21fdcabd726bf928f5869ddfb6` adds direct Answer and
Review controls for existing eligible pending requests. Multiple requests open
explicit per-request selection. Native forms show the available normalized
question/options or supplied approval text; opening and closing do not submit
a response. Missing content has exact-task recovery, including a Close-only
unavailable modal if display content expires after an authorized Home click.

Shared current request authority owns selection. Checks cover owner, provider
installation/application, attachment, environment/session, thread/turn,
request kind/identity, plan, fence, capability, expiry and disposition. This
increment also closes a missing environment-generation equality at controller
creation/restore. Replay aliases for the same native request appear once in
Home, while baseline correlation issuance, expiry and response consumption
remain unchanged. Replacement request correlations refresh the rendered view
even when the preview text is identical.

Display bodies remain transient in existing driver pending entries: eight
displays and 256 KiB per driver, with one 16 MiB Hub ceiling and a 24-hour
display lifetime. Allocation is charged before cloning and released only at
the last body reference. Overflow preserves native requests and reports display
unavailable. A real Native driver/controller regression confirms content still
joins current Home authority after successful delivery removes its outbox
entry, without putting the body in persisted core state or answering upstream.

Changed tracked files are `controller.rs`, `driver.rs`, `hub.rs`,
`mission_control.rs`, `slack.rs`, `slack_transport.rs` and `state.rs` under
`crates/spacesuit-radio/src/`, and `docs/guides/radio-and-slack.md`.

Final source validation:

- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows pass, 747 passed and 13 existing ignores.
- `docker exec -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  -w /review spacesuit-wp021-pending-linux-20260906 cargo test --offline
  --workspace --all-targets --all-features --quiet`: Linux pass, 822 passed
  and 13 existing ignores, including 313 Radio tests.
- Strict workspace Clippy passed on Windows with `--locked` and in that Linux
  container with `--offline`, both with `--all-targets --all-features -- -D warnings`.
- `cargo fmt --all --check` and `git diff --check`: pass.
- The disposable build image initially lacked some locked dependency archives
  and formatter/linter components. Supplying cached archives and the pinned
  components, then selecting the actual compiler for the environment-clearing
  process test, resolved the test-environment failures. The final Linux run
  used networking disabled. No product code or assertions were weakened.
- The complete pre-implementation trusted specification tooling run passed at `a1e40a1`
  with bootstrap and validator exit 0 in 294,688 ms, using the same base,
  anchor generation and enforcement root recorded above. Final trusted
  validation passed at `f0948d7917d58d21fdcabd726bf928f5869ddfb6`, with
  bootstrap and validator exit 0 in 297,803 ms, base
  `9ebcb3ab4581d9160faaabe082edbba9e976e12a`, anchor generation 1, and
  enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

No installed Hub image or live Slack view was updated. Slack Web and native
iPhone proof remains open; these tests do not prove phone usability or push
delivery. Full-response reading, shared Concise/Standard, notification settings,
Fresh/Reuse and remote deletion remain unfinished parts of the requested
interface. This increment does not accept aggregate gates or the separately
proposed launch-material storage and network-policy placement.

## Home project notification preference implementation (2026-09-06)

Commit `8061979214ca4794f4566dfa49c552bbeff89f24` exposes Off, Needs
attention, and Attention and completion in Home project detail to the
currently registered owner; the last remains the default.
The saved value is visible without editing authority, and Radio-disabled
views offer no editing action. Changes require exact current provider, owner,
project/channel registration and notification-control revision, independently
of environment, task and Runtime Controller availability. Needs you remains
visible under every policy.

The private durable revision advances for actual policy changes, project
registrations and detachments. Tests cover exact native selection, crossed
authority, stale and expired controls, policy reversal, reused registration
IDs, no-ops, revision exhaustion and legacy state without the field. Old
selections never replay automatically after an uncertain save.

A loopback Socket Mode test exercises native selection through the decoder,
router and Hub save handler. At the first non-forwarded Web API connection,
the acknowledgement is already available and the new policy/revision is
readable from the real store. Deliberately failed Home publication preserves
that state across reopen, with zero environment-session opens or Controller
calls and no registered environment or task. Actual-disk fault tests also
prove that a committed write reported as failed updates the owner's verified
snapshot and rejects old controls/CAS; failed write plus unreadable readback
stops the owner and refuses reads until restart. Repairing only the test
fixture restores its prior committed state.

A Native driver/controller regression preserves the same service and driver,
active turn, writer fence, pending approval, queued work, outbound delivery and
wire output through all three policies and local route reconciliation. Only
notification eligibility changes. This is deterministic continuity evidence.

Changed tracked files are `hub.rs`, `hub_state.rs`, `mission_control.rs`,
`mission_control_correlation.rs`, `service.rs`, `slack.rs` and
`slack_transport.rs` under `crates/spacesuit-radio/src/`, plus
`docs/guides/radio-and-slack.md`.

Final source validation:

- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows pass, 756 passed and 13 existing ignores.
- `docker exec -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  -w /review spacesuit-wp021-pending-linux-20260906 cargo test --offline
  --workspace --all-targets --all-features --quiet`: Linux pass, 842 passed
  and 13 existing ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  Windows pass. `docker exec
  -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  -w /review spacesuit-wp021-pending-linux-20260906 cargo clippy --offline
  --workspace --all-targets --all-features -- -D warnings`: Linux pass.
- `cargo fmt --all --check` and `git diff --check`: pass.
- Complete preimplementation trusted specification tooling validation passed at
  `f0948d7917d58d21fdcabd726bf928f5869ddfb6`, with bootstrap and validator
  exit 0 in 296,269 ms, using the unchanged base, anchor generation and
  enforcement root recorded above. Final trusted validation passed at
  `8061979214ca4794f4566dfa49c552bbeff89f24`, with bootstrap and validator
  exit 0 in 296,700 ms, base
  `9ebcb3ab4581d9160faaabe082edbba9e976e12a`, anchor generation 1, and
  enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

No installed Hub image or live Slack view was updated for this increment.
Native Slack Web/iPhone interaction and visual qualification, mobile push and
live rollout remain unproved. Full-response reading, shared Concise/Standard,
Fresh/Reuse and remote deletion remain unfinished; no aggregate gate or
full-interface completion is claimed.

## Remote retained Stop drain implementation (2026-09-06)

Commit `cb02b62ac50d594ca3182ed110c340f2f2b73a65` fences the exact
environment before its accepted remote Stop drains existing work. Each
attachment freezes its first authoritative active target in one existing
durable Interrupt job. Recovery retains that target and command disposition;
an uncertain dispatched interrupt is never automatically replayed. Ordinary
queued work, other Authorized controls and attachment acquisition remain held.

Compute dispatch requires a fresh successful read of every exact current
upstream thread: strict Idle, no in-progress turn, synchronized Hub/core/driver
identity and generations, settled active work and pending requests, and
terminal effects staged through the durable outbox. Cached Idle, NotLoaded,
missing service or core, local terminal synthesis and an interrupt
acknowledgement cannot supply that proof. Definitive failures and retries
retain the unavailable route. A fresh authorized Stop after a terminal known
failure can admit another attempt without reopening ordinary work.

The Linux native-session integration fixture exercises the actual Hub recovery
error path, driver event drain and Unix Runtime Controller client. A missing
service, fresh active observation, stale Hub generation and NotLoaded each
prevent a Controller request. Authoritative interruption is drained and its
effects remain durable despite retryable provider publication failure; only a
subsequent strict Idle read permits the exact retained Stop request and a
validated fixture receipt. The focused test passed in 0.36 seconds and is
included in the full Linux suite. This proves deterministic integration, not
a live upstream or runtime-engine stop.

Changed tracked files are `controller.rs`, `driver.rs`, `hub.rs`,
`hub_state.rs`, `mission_control.rs` and `service.rs` under
`crates/spacesuit-radio/src/`, plus `docs/guides/radio-and-slack.md`.
No public interface, schema, persisted field, process or store was added.

Final source validation:

- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows pass, 772 passed and 13 existing ignores.
- `docker exec -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  -w /review spacesuit-wp021-pending-linux-20260906 cargo test --offline
  --workspace --all-targets --all-features --quiet`: Linux pass, 860 passed
  and 13 existing ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  Windows pass. `docker exec
  -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  -w /review spacesuit-wp021-pending-linux-20260906 cargo clippy --offline
  --workspace --all-targets --all-features -- -D warnings`: Linux pass
  in 16.72 seconds.
- `cargo fmt --all --check` and `git diff --check`: pass.
- Complete preimplementation trusted specification tooling validation passed at
  `8061979214ca4794f4566dfa49c552bbeff89f24`, with bootstrap and validator
  exit 0 in 296,443 ms. The final external trusted bootstrap ran once with
  isolated Python `-I -B`, the explicitly selected trusted Git executable,
  `--base-commit 9ebcb3ab4581d9160faaabe082edbba9e976e12a` and
  `--head-commit cb02b62ac50d594ca3182ed110c340f2f2b73a65`.
  Its actual receipt reports pass, bootstrap and validator exit 0 in
  297,007 ms, anchor generation 1, and unchanged enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

The installed Hub and live Slack view were not updated. Native Slack Web/iPhone
Stop, the live quiescence/crash matrix and archived/deleted-attachment Stop
remain unproved. The archived/deleted source limitation below still applies:
no missing-record or NotLoaded exception establishes settlement. No aggregate
gate or complete-interface acceptance is claimed.

## Routine progress in Home implementation (2026-09-06)

Commit `fcc9b6382c15face058f14b28974c627b46d56a9` removes the
controller's transient progress buffer and new progress publication. Exact
current progress events still update the driver's bounded Home projection;
they create no new provider conversation reply under any notification policy.
Attention and terminal events retain their existing delivery path. A final
answer is supplied independently of streamed deltas, within existing bounds.

The native-session Hub fixture exercises the real driver/controller and Home
projection: repeated progress updates Home with zero provider conversation
requests, no extra app-server requests and no queued dispatch. The independent
terminal answer is preserved exactly in the durable outbox. A separate
real-store test reopens previously staged Progress after a failed delivery,
preserves its ciphertext, content digest, identity and expiry, and removes the
record only after a delivery receipt. Existing durable Progress still retries.
These are deterministic tests; they do not establish live client behavior.

The four tracked files are `controller.rs`, `driver.rs` and `hub.rs` under
`crates/spacesuit-radio/src/`, plus `docs/guides/radio-and-slack.md`.
Production behavior changes only in the controller; driver and Hub changes
are tests. No interface, schema, store, dependency, process or cache was added.

Validation:

- `cargo test --locked -p spacesuit-radio --lib progress --quiet`:
  five passed, no ignores, 0.29 seconds.
- `docker exec -w /review
  -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  spacesuit-wp021-pending-linux-20260906 cargo test --offline
  -p spacesuit-radio
  native_progress_updates_home_without_posts_and_preserves_the_terminal_answer
  --quiet`: one passed, 0.11 seconds.
- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows pass, 773 passed and 13 existing ignores.
- `docker exec -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  -w /review spacesuit-wp021-pending-linux-20260906 cargo test --offline
  --workspace --all-targets --all-features --quiet`: Linux pass, 862 passed
  and 13 existing ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  Windows pass, 10.35 seconds. `docker exec
  -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc
  -w /review spacesuit-wp021-pending-linux-20260906 cargo clippy --offline
  --workspace --all-targets --all-features -- -D warnings`: Linux pass,
  25.45 seconds. These final strict checks compile the one assertion-only
  clone-to-slice correction made after the full test runs.
- `cargo fmt --all --check` and `git diff --check`: pass.
- Complete preimplementation trusted specification tooling validation passed at
  `cb02b62ac50d594ca3182ed110c340f2f2b73a65`, with bootstrap and validator
  exit 0 in 296,761 ms. The final verified external bootstrap used isolated
  Python `-I -B`, the explicitly selected trusted Git executable,
  `--base-commit 9ebcb3ab4581d9160faaabe082edbba9e976e12a` and
  `--head-commit fcc9b6382c15face058f14b28974c627b46d56a9`.
  Its actual receipt reports pass, bootstrap and validator exit 0 in
  296,716 ms, anchor generation 1, hash profile
  `spacesuit.spec-tools-enforcement-root/v2`, and unchanged enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

The installed Hub and live Slack view were not updated. Native Slack Web/iPhone
proof remains open. Full-response reading, shared reply style, Fresh/Reuse,
creation and deletion remain unfinished; this increment accepts no aggregate
gate. The task-owned isolated Linux test container was removed after verifying
its exact identity; no product runtime was changed by cleanup.

## Task terminology follow-up (2026-09-06)

Commit `1b9e37322696b01097abf65f9c381ddb43ec97e7` changes exactly four
task-facing notices in `crates/spacesuit-radio/src/hub.rs`: environment
selection, unavailable Remote pairing, fork completion and resume failure.
They now call the work item a task. The `resume <thread-id>` command and
technical identifier meaning are preserved. No behavior or contract changes.

`cargo check --offline -p spacesuit-radio --all-targets` passed on Windows in
18.85 seconds; rustfmt and `git diff --check` passed. No new tests were added
for these wording-only edits. The relevant existing Hub tests are Unix-only
and were not rerun after the task-owned container's removal. The attempted
Linux command ran no tests because that container was absent; no replacement
infrastructure was created. The full Windows/Linux and trusted specification tooling
results above remain evidence for the preceding functional commit `fcc9b63`.

## Saved question preview implementation (2026-09-06)

Commit `aeb8bd539fddde0b38a02b460e12cffed744af1a` renders the existing
normalized question in the native message and notification fallback text.
Multiple questions show their count and first question. The descriptive
preview is limited to 1,500 Unicode scalar characters, including its label and
any literal truncation marker, before Slack escaping. The existing Answer
questions control retains the original complete question payload.

Two portable payload tests prove single-message deterministic delivery
identity, mention escaping, unchanged control payload, and preservation of
serialized source-envelope bytes and digest. They add no disk or encrypted
spool test. Only `crates/spacesuit-radio/src/slack_transport.rs` and
`docs/guides/radio-and-slack.md` changed. The existing FR-RADIO-011-NOTIFICATIONS,
SPEC-RADIO-003-MISSION-CONTROL, TC-ACC-RADIO-003 and WP-021 T004 reason-preview
requirement needed no canonical amendment, interface, store, process or
dependency. Full canonical validation at `fcc9b63` remains the
preimplementation evidence for that unchanged contract.

Validation:

- `cargo test --offline -p spacesuit-radio slack_transport::tests --quiet`:
  42 passed.
- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows pass, 775 passed and 13 existing ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  final pass, 9.33 seconds. Its initial failure was only `useless_vec` in a new
  fixture; replacing that Vec with an array changed no runtime behavior.
- `cargo test --locked -p spacesuit-radio question_preview --quiet`:
  two passed, none failed or ignored, 0.02 seconds after the fixture correction.
  The final strict check also compiled that correction; later trace-comment
  corrections changed no executable code.
- `cargo fmt --all -- --check` and `git diff --check`: pass.
- The first trusted full run at `aeb8bd5` failed in 295,443 ms with bootstrap
  exit 1 and validator exit 2. Code-linkage diagnostics identified two test
  comments using the unknown shortened ID `FR-RADIO-011`. Comment-only commit
  `d4a3390473a01778d6713998b730bff7c2e4f06b` replaced them with the full
  canonical ID. `python -I -B bin/spec-tools validate code-linkage --profile agent`
  then passed through the existing trusted Python environment.
- The verified external bootstrap reran with isolated Python `-I -B`, the
  explicitly selected trusted Git executable,
  `--base-commit 9ebcb3ab4581d9160faaabe082edbba9e976e12a` and
  `--head-commit d4a3390473a01778d6713998b730bff7c2e4f06b`.
  Its actual receipt reports pass, bootstrap and validator exit 0 in
  304,764 ms, anchor generation 1, hash profile
  `spacesuit.spec-tools-enforcement-root/v2`, and unchanged enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

Linux was not rerun for this portable renderer change; the prior 862-test
Linux result remains scoped to `fcc9b63`. The installed Hub was not updated,
and native Slack publication or push behavior is unproved. At this commit,
complete project, task and action preview context remained unfinished and
separate from the pending reader proposal. No aggregate gate or full-interface
completion is claimed.

## Current notification context implementation (2026-09-06)

Commit `453a9b9936c5fcfb48f7125bcb24a9514eef43a0` adds current project and
task labels to the first existing notification request. The Hub prepares this
descriptive context before normal, retained-Stop drain, recovered and
acquisition-result provider delivery. It validates the exact current owner,
project ACL, installation, environment, attachment, native session,
app-server, thread, generation and routing fences, and the transport rechecks
the exact provider conversation. An existing native snapshot supplies the
objective or title without a new app-server call. Labels describe current
state; they do not become immutable event-time source content. Missing labels
remain visibly unavailable.

Project and task labels are limited to 80 and 96 Unicode scalar characters,
including shortening markers. The combined prefix is bounded to 240 raw and
1,000 escaped scalar characters. The private transient route field has a
conservative budget of 3 KiB per route, or 24 MiB across the existing 8,192
route limit, excluding allocator overhead. Preparation skips empty output
batches and clears context across calls, errors and teardown. It adds no
public interface, envelope field, store, map, process or dependency.

The renderer decorates the first request after existing source partitioning.
It preserves the source envelope and digest, deterministic delivery identities,
expiry, original pending controls, notification policy and single owner
mention. The reason preview still comes from the durable presentation. Native
blocks receive inert descriptive context; ordinary text replies do not gain
context-only blocks. Existing file delivery uses its initial comment without
an extra request. If the actual rendered text plus escaped context would exceed
the existing 40,000-character message limit, optional context is omitted and
the original delivery proceeds. That case does not meet complete-context
qualification; it is not a passing substitute for the requested full context.

The native-session Hub test drives actual `NativeCodexDriver` events, current
title changes, the controller, preparation helper and `SlackConnection`. It
rejects crossed authority and stale routes before provider I/O, exercises
missing and long labels, and recovers the original source envelope from the
encrypted outbox after publication failure, comparing its serialized bytes
and digest. It does not compare ciphertext bytes or prove successful native
Slack publication: the local proxy intentionally fails after CONNECT.
Separate payload tests inspect constructed text, native blocks and file
comments. The failed-acquisition service test exercises the actual
pre-dispatch rejection, context hook, failed job and receipt cleanup through
a test provider. The existing rejection form is required because that failure
has no dispatched command identity; no retained-envelope migration is added.

The six tracked files are `crates/spacesuit-radio/src/controller.rs`,
`driver.rs`, `hub.rs`, `service.rs`, `slack_transport.rs` in that same directory,
and `docs/guides/radio-and-slack.md`. The directly affected canonical amendment
passed full trusted validation before implementation at `d4a3390` in
296,750 ms. Later implementation-inventory corrections passed focused schema
and trace checks; the final full run below covers the committed result.

Validation:

- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows pass, 782 passed and 13 existing ignores.
- In the task-owned isolated Linux test container, Rust 1.94.1
  `cargo test --offline --workspace --all-targets --all-features --quiet`:
  pass, 873 passed and 13 existing ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  Windows final pass, 12.68 seconds. The equivalent Linux command with
  `--offline` passed in 24.66 seconds. Initial assertion-only lint failures
  were corrected; no check was waived.
- `cargo fmt --all -- --check` and `git diff --check`: pass.
- The verified external bootstrap ran with isolated Python `-I -B`, the
  explicitly selected trusted Git executable,
  `--base-commit 9ebcb3ab4581d9160faaabe082edbba9e976e12a` and
  `--head-commit 453a9b9936c5fcfb48f7125bcb24a9514eef43a0`.
  Its actual receipt reports pass, bootstrap and validator exit 0 in
  297,240 ms, anchor generation 1, hash profile
  `spacesuit.spec-tools-enforcement-root/v2`, and unchanged enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

The task-owned isolated Linux test container was removed after its exact
identity and idle state were verified. The installed Hub was not rebuilt or
restarted, and no live Slack publication, upload or physical iPhone push was
proved by this increment. Native complete-context qualification, the pending
reader and Settings proposals, shared reply preference, root-prompt routing,
Fresh/Reuse, creation, deletion and the existing lifecycle/platform acceptance
cells remain open. This increment accepts neither the full goal nor an
aggregate gate.

## Owner clarification after the implementation handoff (2026-09-06)

The owner clarified that existing native network enforcement should be kept
where it is the simplest reliable design. Host portability, avoiding host
elevation, and sharing the ordinary/strong lifecycle remain priorities; moving
the gateway into a container is not the objective. The existing network
architecture and its evidence are unchanged.

The proposed Concise/Standard control was an external design misunderstanding.
The intended optional control displays a separate model-generated summary of
an existing complete answer. It changes no task instructions, future replies,
model settings or original conversation; full answers remain available on
desktop. No future-reply style control had been implemented. Existing Home
excerpts do not establish a model-summary capability.

The external implementation proposal has been replaced with a short practical
direction, and its bundled full-response-reader approval request is withdrawn.
No reader implementation, protocol migration or network relocation is thereby
approved or completed. The complete-answer access and optional-summary paths
still need scoped implementation/feasibility evidence. The corrected prototype
is illustrative, not native Slack proof. This clarification changes no
executable code, canonical product boundary or gate verdict.

The owner's subsequent direction defers the standard/concise or Summary / Full
response toggle and separate model-generated summaries until actual live use
demonstrates a need. They are excluded from the current goal, including summary
feasibility work. Complete original response access remains required. The
prototype no longer exposes that toggle; it is not an acceptance target.

The owner then clarified that every reply belongs in the normal task
conversation in full. There is no separate response reader. The subsequent
smaller reader proposal and its approval request are withdrawn as well.
Required display work is native Markdown formatting, readable code and tables,
links and visible authorized images in the ordinary reply, with consecutive
messages only where Slack limits require. The external analysis, amendment
and concept now reflect this direction. Their sample rendering does not prove
the installed Slack adapter's behavior.

## Current-model chooser correction (2026-09-06)

Commit `09849a2b54b6d31704b1f55d56ba114d78be8dcd` makes the conversation
chooser initially select the exact model
reported with its live catalog, preserving server order and never substituting
the first or default option. An absent, stale or menu-excluded selection stays
unselected. Task Details labels the existing action **Model and effort**.
Only `mission_control.rs`, `slack_transport.rs`, their existing catalog tests
and the Slack guide change; no interface or canonical requirement changes.
FR-RADIO-010, SPEC-RADIO-003 and TC-CON-RADIO-003 already own this behavior.

- The trusted specification tooling bootstrap invocation recorded above passed before
  implementation at `453a9b9936c5fcfb48f7125bcb24a9514eef43a0`: validator
  exit 0, 300471 ms, unchanged base/anchor/enforcement digest.
- `cargo test -p spacesuit-radio model_catalog`: 4 passed.
- `cargo test --workspace --all-targets --quiet`: native Windows, 782 passed,
  13 existing ignores.
- `cargo clippy --workspace --all-targets --quiet -- -D warnings`,
  `cargo fmt --all -- --check`, and `git diff --check`: passed.
- Independent source review found no blocking issue. No Linux rerun or native
  Slack observation is claimed for this presentation-only correction; the
  installed Hub remains unchanged and the requested Settings modal is open.

## Minimal native ordinary replies (2026-09-06)

Commit `8040e57947fd4711cca40deebe21fa1002876e53` implements the owner's
approved minimal native policy in existing `slack_transport.rs`, its colocated
tests, `driver.rs` and the Slack guide. Ordinary Final parts reach Slack as
unchanged native Markdown. A part containing raw `<@` or `<!` uses labeled
original plain-text sections regardless of Markdown context. Mechanical cuts
preserve all source characters and whitespace, prefer nearby paragraph/line/
word boundaries, and enforce both 12,000 source characters and the escaped
fallback limit with fixed owner/context headroom. Formatting spanning separate
messages may change. The task-authored parser and dependency are removed;
Cargo manifests and lockfile match the preceding commit.

All body parts precede file uploads and completion, without an initial comment
duplicating the body. A delivery receipt requires every body and file operation
to succeed without a provider truncation warning. Final part IDs use a private
versioned domain and bind the full original, complete ordered partition and
fixed-width source offsets; current notification changes cannot repartition a
retry. The existing at-least-once guarantee still permits repeated content.
An upstream final exceeding the unchanged 65,536-character bound now produces
an explicit Radio limitation notice while preserving the actual upstream turn
outcome. This does not resolve that completeness limit.

Validation:

- `cargo test -p spacesuit-radio slack_transport::tests --lib -- --nocapture`:
  55 passed. Tests cover exact native/literal source, Unicode and escaped wire
  bounds, control spellings and split boundaries, notification/recovery
  invariance, and partial body/file failures with fresh upload IDs per attempt.
- `cargo test --workspace --all-targets --quiet`: Windows, 790 passed,
  13 existing environment-dependent ignores.
- `cargo clippy --workspace --all-targets --quiet -- -D warnings`,
  `cargo fmt --all -- --check`, and `git diff --check`: passed.
- Independent production and test review found no blocking issue.
- Full trusted pre-implementation validation passed at `09849a2` in
  300,345 ms. The final isolated Python `-I -B` bootstrap, with explicitly
  selected trusted Git, `--base-commit 9ebcb3ab4581d9160faaabe082edbba9e976e12a`
  and `--head-commit 8040e57947fd4711cca40deebe21fa1002876e53`, passed in
  305,597 ms with validator exit 0, anchor generation 1, hash profile
  `spacesuit.spec-tools-enforcement-root/v2`, and enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

`docker build --file images/radio-hub/Dockerfile --tag
spacesuit-radio-hub:wp021-8040e57 .` passed, including the Linux release build in
87 seconds. The resulting local image is 41,629,177 bytes with digest
`sha256:3834b4f96732f31b590c615aaaa6874ee78687f5e7af29b4250282c9b77ffe45`.
The supported release CLI `radio status` reported an empty outbox immediately
before `radio ensure --image spacesuit-radio-hub:wp021-8040e57`. Ensure passed;
the new Hub is running healthy with zero restarts, ready/enabled, no panic
lock, and unchanged counts of one provider, one project, two environments,
two threads and three attachments. The Controller was not changed.

Supported retained `launch --session remote-pair-test --format json` passed
without rebuild, pairing or client attachment. Compute is running; the private
read-only Hub get-environment operation reports environment generation 1,
route generation 8 and app-server process generation 4. A scoped read of
existing non-secret routing metadata confirms the observed private Slack test
conversation remains uniquely attached to that exact environment, with no
unavailable or cleanup-pending marker and an empty outbox. This establishes
local preparation only. No test message has been sent. Native Slack Web/iPhone
reply qualification remains unproved, and neither the complete interface
goal nor an aggregate gate is accepted.

## Live Settings implementation and bounded Web observation, 2026-09-06

Commit `276390ef0ecedcccd2d5059a4f464e62f660b9cb` implements the live Settings
increment in the existing Radio core/controller, Hub, Slack adapter and Mission
Control view. Native choices bind exact current authority, revision and original
expiry. Admission commits consumption, job and stamp together; duplicate events
recover the original job. Existing dispatch and driver confirmation settle the
change. Successful native selections update the view; actual mutation failures
retain durable Attention. Competing text selections use the existing rejection
path with pending/refresh guidance. Opening, paging and closing create no
mutation job. No process, dependency, public operation or separate store was
added. Follow-up `91fd74ce8a4b3d58ad2549ef486cb485ed6c3900` corrects two test-comment
requirement references only; production behavior is unchanged.

Final production-source validation:

- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows, 802 passed, 13 existing environment-dependent ignores.
- `docker exec -e RUSTUP_TOOLCHAIN=1.94.1-x86_64-unknown-linux-gnu -w /review
  spacesuit-wp021-settings-linux-20260906
  /usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/cargo test
  --offline --workspace --all-targets --all-features --quiet`:
  Linux, 895 passed, 13 existing environment-dependent ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  and the same Linux container command with `cargo clippy --offline --workspace
  --all-targets --all-features -- -D warnings`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- The first full trusted post-implementation validation found two abbreviated
  requirement IDs in test comments. After correcting them, focused linkage,
  front-door and workflow checks passed. Full trusted validation on `91fd74c`
  passed in 301,965 ms with exit 0, immutable base
  `9ebcb3ab4581d9160faaabe082edbba9e976e12a`, anchor generation 1,
  `spacesuit.spec-tools-enforcement-root/v2`, and enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
  The trusted bootstrap command and pinned interpreter are the same as the
  preceding validation, with head `91fd74ce8a4b3d58ad2549ef486cb485ed6c3900`.

`docker build --file images/radio-hub/Dockerfile --tag
spacesuit-radio-hub:wp021-276390e .` passed, including the Linux release build
in 91 seconds. Image digest is
`sha256:9d3891a64278512d6948d6e4f3dd103f2cd12fa8ad9ae8928c4e6b310c1f9dba`,
size 41,698,437 bytes. It contains the tested production code; the later source
commit changes only test comments. The task-owned Linux test container was
removed after final checks; no unrelated container or image was removed.

The supported release CLI reported an empty outbox immediately before
`radio ensure --image spacesuit-radio-hub:wp021-276390e`. Ensure passed.
The new Hub is running healthy with zero restarts, ready/enabled, no panic lock,
and unchanged counts of one provider, one project, two environments, two
threads and three attachments. A bounded in-memory comparison of all three
existing Radio snapshots found identical jobs, logical-message records and
history watermarks before and after: 11 jobs and 11 logical messages in total,
with no queued jobs or pending outbox records. No state reset or registration
replacement was performed. The Runtime Controller was unchanged.

On actual Slack Web, Home All work and the retained task's Details opened.
More > Settings opened a readable native modal showing current
`gpt-5.6-sol` / `ultra`, matching task Details. The model menu showed seven
ordered models; the effort menu showed `low`, `medium`, `high`, `xhigh`, `max`,
`ultra`. Refresh kept the current values, and Close dismissed the modal.
No option was selected and no message was sent. After opening, inspecting,
refreshing and closing, the same jobs/logical-message/watermark comparison
remained identical and queues/outbox remained empty. No screenshot corpus or
raw provider transcript was retained. This proves the bounded read-only Web
journey, not actual setting mutation, delayed confirmation, stale/replay
handling in Slack, or native iPhone behavior. Those native cells remain open.

## Historical implementation handoff (September 6)

The live Settings and registered Fresh/Reuse increments are implemented,
validated and installed as recorded in their dated sections. The current source
is `b0ffe4974ff07674fdd46c4ebe87db85cfee6461` on the existing PR #78 branch.
Their bounded read-only Web journeys passed; native mutation, creation/first-reply
and owner-deferred iPhone qualification remain.
PR #78 is open with that exact pushed head and the updated title
`Add Fresh tasks and improve Slack mission control`. The source worktree is
clean; GitHub reports no checks for this branch. Local required checks are
recorded below.

The revised-interface commits after `6a9518f` change these tracked files:

- `crates/spacesuit-radio/src/controller.rs`
- `crates/spacesuit-radio/src/driver.rs`
- `crates/spacesuit-radio/src/hub.rs`
- `crates/spacesuit-radio/src/hub_state.rs`
- `crates/spacesuit-radio/src/lib.rs`
- `crates/spacesuit-radio/src/mission_control.rs`
- `crates/spacesuit-radio/src/mission_control_correlation.rs`
- `crates/spacesuit-radio/src/service.rs`
- `crates/spacesuit-radio/src/slack.rs`
- `crates/spacesuit-radio/src/slack_transport.rs`
- `crates/spacesuit-radio/src/state.rs`
- `docs/concepts/mission-control.md`
- `docs/guides/radio-and-slack.md`

The directly affected canonical amendments and this result remain local and
ignored under the specification storage policy. The external implementation
direction records the remaining interface scope and the owner's corrections
above. Both reader proposals are withdrawn. No reader-related owner decision
is pending. The ordinary reply implementation and deterministic multipart/file
delivery checks pass as recorded above; native qualification is still open. The
separate existing provider-format discrepancy is technical debt and is not
automatically a prerequisite for those adapter fixes.

The installed Hub now runs `b0ffe49`; the Controller runs the unchanged host
production source from `9f1ec26`, as recorded below.
Complete the requested Slack Web and physical iPhone journeys and continue
the remaining interface implementation and required boundary decisions.
Source tests do not prove those native journeys,
live Fresh/Reuse creation and first replies, deletion, complete formatted ordinary replies, the
complete Settings mutation/recovery journey, or archived/deleted-attachment Stop settlement. Those claims
remain open; no aggregate gate is accepted.

## Boundaries on the result

- The revised Settings source and direct canonical amendment are implemented,
  validated and installed. The bounded read-only Slack Web journey passed;
  native mutation/recovery and iPhone qualification remain. Full
  provider-v4 conformance remains open; this bounded modal and signed-selection
  increment does not establish aggregate identity/action/presentation alignment.
- The bounded live observations and deterministic tests do not accept the
  complete amended lifecycle claims. The integrated quiescence/ordering and
  full-removal crash/retry matrix remain open before aggregate acceptance.
- The September 6 source audit leaves retained Stop with an archived/deleted
  attachment unproved on pinned Codex revision
  `78c290807ce710180111df227df3b7a4fe845452`. Unloaded archived threads can
  return `NotLoaded`; deleted-thread reads can return an untyped generic
  invalid-request error. Upstream removes the loaded thread before waiting for
  shutdown and continues teardown after submission failure or timeout, so
  neither observation proves turn settlement. Stop remains fail-closed; no
  runtime exception or live acceptance is claimed. Sources:
  [app-server documentation](https://github.com/openai/codex/blob/78c290807ce710180111df227df3b7a4fe845452/codex-rs/app-server/README.md),
  [teardown and read implementation](https://github.com/openai/codex/blob/78c290807ce710180111df227df3b7a4fe845452/codex-rs/app-server/src/request_processors/thread_processor.rs),
  [error encoding](https://github.com/openai/codex/blob/78c290807ce710180111df227df3b7a4fe845452/codex-rs/app-server/src/error_code.rs).
- On 2026-09-05, the WP-021 `spec.md` acceptance-evidence wording was corrected
  to require worker quiescence before compute stop, matching its existing
  Goals and Scenario 7, its `plan.md`, and `TC-ACC-RADIO-003` step 9. This
  resolves the wording conflict without adding a requirement or establishing
  either unproved crash cutpoint or a gate verdict.

- The current upstream Default mode did not expose `request_user_input` during
  the live Slack run. Radio's signed question-modal path passes contract tests,
  but this result does not claim a live modal when the upstream session does
  not emit that request.
- Native iPhone Slack reply and visible mention passed. The App Home
  conversation-navigation repair passed in the browser; physical iPhone
  direct-link retest and complete visual usability qualification remain pending.
- Physical macOS Docker Desktop/OrbStack conformance remains deferred to the
  owner's MacBook Pro and still blocks the final cross-platform G8R verdict.
- The repository-guide trust refresh was reviewed separately and merged in
  PR #77; it changed no executable tooling or validation rule.
- Kubernetes control-plane support remains outside WP-021. The subsequently
  approved registered Fresh creation amendment is within WP-021; its incomplete
  source checkpoint is recorded below.

No provider token, provider content, prompt, attachment, result bytes, private
path, opaque session value, or hidden reasoning is retained in this report.

## Registered Fresh source checkpoint — 2026-09-06

Fresh/Reuse implementation is incomplete and uninstalled. The current source
changes remain uncommitted on the existing WP-021 branch at base HEAD
`91fd74ce8a4b3d58ad2549ef486cb485ed6c3900`. This checkpoint accepts no gate.
The last verified installed Hub remains the Settings increment recorded above;
current Docker access is denied, so its present health has not been rechecked.

The draft source implements registered host creation and exact retry/cancel,
durable recovery of pending Hub registration, native New task controls,
paginated Reuse destinations and their existing tasks, blank task presentation,
and creation-state admission checks. Host recovery retains the original
environment, launch inputs, and resources when adopting the exact next retry.

The owner clarified that each new Fresh launch must read the current
`spacesuit.yaml` at the registered project path. Registration does not freeze
the file or the filesystem directory identity. The Windows file-id dependency
proposal is withdrawn; no dependency was added. The directly affected canonical
contract now states this behavior. Source still contains the former registration
configuration/directory checks and configured-ref substitution; their correction
is pending the required full validation gate. An already-started operation must
retain its original launch configuration and resolved source during recovery.

The canonical Ready publication amendment also remains unimplemented. It requires
an exact confirmed root-edit timestamp before ordinary input admission, including
history and delayed live delivery, and recovery of ambiguous publication before
any competing root edit. Existing admission checks alone do not prove that
messages sent before Ready cannot later replay. Actual Slack edited-message
metadata and the complete first-reply journey still require native qualification.

Completed checks for this source checkpoint:

- `cargo test --offline -p spacesuit-radio --lib`: 342 passed, one ignored.
- `cargo clippy --offline -p spacesuit-radio --all-targets --all-features -- -D warnings`: passed.
- `cargo test --offline -p spacesuit-cli fresh --bin spacesuit`: four passed.
- `cargo clippy --offline -p spacesuit-cli --bin spacesuit -- -D warnings`: passed.
- `"C:/Program Files/Python/Python313/python.exe" -I -B bin/spec-tools validate schema`: passed.
- `"C:/Program Files/Python/Python313/python.exe" -I -B bin/spec-tools validate traces`: passed.
- `"C:/Program Files/Python/Python313/python.exe" -I -B bin/spec-tools validate coverage`: passed.
- `"C:/Program Files/Python/Python313/python.exe" -I -B bin/spec-tools validate interfaces`: passed.

The required full trusted bootstrap was attempted using the externally trusted
base `9ebcb3ab4581d9160faaabe082edbba9e976e12a` and HEAD above, following
`.github/spec-tools/README.md`. The system Git candidate was rejected with
`git-executable-hardlink`; the bundled physical Git candidate was rejected with
`git-executable-path-unreadable` because the current access profile denies
inspection of a required ancestor. No trust rule was changed or bypassed.
The full validation gate therefore has not passed for the latest amendments,
and implementation of those amendments has not begun. Windows checks exclude
the Unix-only Hub coordinator and its newly added tests. Linux cross-compilation
also stopped at a missing native cross-compiler; it supplies no integration proof.

Changed source files, relative to their listed directories:

- `crates/spacesuit-cli/src/commands/`: `fresh.rs` (new), `mod.rs`, `radio.rs`,
  `runtime.rs`, `extensions/operations/mod.rs`, `foundation/controller.rs`,
  `foundation/launch.rs`.
- `crates/spacesuit-core/src/runtime_control/`: `contract.rs`, `controller.rs`,
  `mod.rs`, `store.rs`, `wire.rs`.
- `crates/spacesuit-provider-docker/src/`: `lib.rs`, `provider.rs`,
  `radio_system.rs`, `runtime_control.rs`, `bin/spacesuit-runtime-controller.rs`.
- `crates/spacesuit-radio/src/`: `hub.rs`, `hub_state.rs`, `lib.rs`,
  `mission_control.rs`, `mission_control_correlation.rs`,
  `runtime_controller_client.rs`, `slack_transport.rs`, `state.rs`.
- `docs/guides/radio-and-slack.md`.

Direct canonical changes are in the WP-021 spec/plan/tasks, Radio Mission
Control SPEC and direct acceptance/security testcases, and host-control runtime
controller FR/SPEC/interface/contract testcase. They and this report remain
local and ignored under `spec/README.md`.

Remaining work: restore access needed by the existing trusted validator and
Docker workflow; pass the full canonical gate; implement and test current-YAML
launch semantics and confirmed-Ready input admission; run the complete package
acceptance commands and Linux integration tests; install and qualify Fresh/Reuse
on Slack Web and physical iPhone. The task-owned Linux test container from this
increment still needs ownership verification and cleanup after access returns.
Confirmed environment deletion, remaining Settings mutation/recovery, complete
formatted ordinary replies, and the other unproved native/Stop cells recorded
above remain part of the full requested interface work. No synthetic Slack test
messages were authorized or sent during this checkpoint.

## Registered Fresh and Ready implementation — 2026-09-07

Commit `9f1ec26e8319ab07c65928e84316687e215b33cd` implements the approved Fresh/Reuse
increment in the 26 source and guide files listed in the preceding checkpoint.
This section supersedes that checkpoint's access restrictions and pending
current-YAML/Ready source work. It accepts no aggregate gate or native journey.

Each actual Fresh launch or relaunch now reads current `spacesuit.yaml` at the
registered project path, including Retry when it launches again. Omitted source
selection remains omitted until native launch; an explicit typed selection stays
bound to the creation. Registration binds project/path/runtime/template/quota
authority without freezing the document or filesystem directory identity.
Recovery of an already-running realization reopens its exact native registration
checkpoint and preserves its applied configuration and resources. Refresh,
reconnect and registration recovery do not apply configuration edits or relaunch.
Ordinary owned-workspace reconciliation can reject an incompatible new source;
it never resets existing files to make Retry succeed.

The native New task form defaults to Fresh, offers explicit Reuse, pages every
eligible exact destination and that destination's existing tasks, and takes no
prompt. Creation reserves a blank conversation without starting a model turn.
The existing bounded Hub state records the Ready edit attempt before publication,
then requires exact authenticated root readback with its provider edit timestamp.
It commits that immutable input boundary before handing off ordinary input.
History and delayed live events both exclude messages at or before that boundary.
An ambiguous update permits readback only; conflicting root edits and cancellation
cleanup wait for reconciliation. Pending publication remains visible in Home.

The existing Controller, native executable and launch flow own preparation,
idempotency, quotas, exact Retry/Cancel and recovery. No dependency, listener,
container, second launcher, prompt buffer or evidence store was added. Fresh uses
the separately enabled foreground native worker and protected bounded local
registration specified by this package. The Controller retains existing v1
profiles and operations while exposing the approved closed v2 creation contract.

Validation of the completed source:

- `cargo test --locked --offline --workspace --all-targets --all-features --quiet`:
  Windows, 886 passed and 13 existing environment-dependent ignores.
- `docker exec -e RUSTUP_TOOLCHAIN=1.94.1-x86_64-unknown-linux-gnu -w /review
  spacesuit-wp021-fresh-linux-20260906
  /usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/cargo test
  --offline --workspace --all-targets --all-features --quiet`:
  Linux, 958 passed and 13 existing environment-dependent ignores.
- Strict complete-workspace Clippy passed on Windows with `--locked --offline`
  and Linux with `--offline`, using `--all-targets --all-features -- -D warnings`.
  Four Unix-only lint findings were corrected without suppressions. The final
  Linux `cargo test --offline -p spacesuit-radio --lib` rerun passed 423 tests
  with one existing network-dependent ignore after those corrections.
- `cargo fmt --all -- --check` and `git diff --cached --check`: passed.
- The common-launch tests prove current-YAML retry selection and running
  registration recovery. The native-driver/loopback-provider handoff test proves
  no pre-Ready history or driver work, durable rejection of delayed early input,
  and exactly one actual thread/turn for the first eligible message. These are
  deterministic source tests, not live Slack evidence.
- Full trusted validation passed before the current-YAML/Ready source changes
  in 276,915 ms. Post-implementation validation at prior HEAD `91fd74c` passed
  in 290,806 ms. Both used the base and enforcement root recorded above.
  A final receipt for committed HEAD is recorded with the package/install result.

The native Slack Ready edit metadata shape and complete first-reply journey
remain unproved. Physical iPhone qualification stays owner-deferred. No new
synthetic provider message was sent for these source tests.

The next Delete environment increment has a concrete unresolved canonical
conflict: `SPEC-RADIO-003-MISSION-CONTROL` names separately confirmed Delete
environment after Ready, while `HLR-PLATFORM-008`,
`FR-HOST-CONTROL-009-RUNTIME-CONTROLLER`,
`SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER`,
`IFC-HOST-CONTROL-RUNTIME-002` INV-4, and the WP-021 spec/plan keep remote purge
out of scope or local-only. The proposed expansion is separately confirmed
permanent removal of one exact registered environment and its owned workspace
and Codex storage through existing stop/quiescence and native cleanup. Owner
direction is pending. No contract invariant or remote deletion operation has
been changed to resolve the conflict silently.

### Final packages, installation and bounded Web observation

The full trusted bootstrap passed on committed `9f1ec26` in 313,502 ms.
Slack Web then exposed a source-selection wording gap. Follow-up
`b0ffe4974ff07674fdd46c4ebe87db85cfee6461` changes the default label to
`Use spacesuit.yaml at launch`, identifies the registered source as advisory,
and makes unavailable guidance mention both registration and its worker.
It changes three existing Radio files and adds no behavior or storage.
The existing native form assertion was updated to the accepted wording.
Focused `cargo test --locked --offline -p spacesuit-radio --lib new_task_ --quiet`
passed all 11 Windows tests; the same Linux container invocation with
`cargo test --offline -p spacesuit-radio --lib new_task_ --quiet` passed all
14 tests. Formatting and diff checks passed. Full trusted validation on this
final commit passed in 302,125 ms, exit 0, anchor generation 1, base
`9ebcb3ab4581d9160faaabe082edbba9e976e12a`, and enforcement root
`sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.
The isolated `.venv` Python launch, externally extracted bootstrap and independently
trusted physical Git followed `.github/spec-tools/README.md` without a trust change.
`bin/spec-tools traces generate` also passed; generated views remain ignored.

Standard package/image commands passed:

- `packaging/windows/package.ps1 -OutputDirectory target/wp021-package-b0ffe49`:
  the clean-source Windows release package built in 1m 53s. Independent archive
  inspection verified the closed layout, both executables, exact source revision,
  all manifest payload hashes and archive SHA-256
  `e53dc392977ee89d71f2d4ed0092906dda78353399f8f566f00193b56a20f815`.
  Its CLI reports `release-0.1.0-b0ffe4974ff0` and the exact final revision.
- `docker build --file images/radio-hub/Dockerfile --tag
  spacesuit-radio-hub:wp021-b0ffe49 .`: release build passed in 108 seconds;
  image SHA-256 `89c45abdff198798d11640fea2c6d943a46d75fc3476b5ba1fbe59a0b296d8c7`,
  41,946,410 bytes.
- `docker build --file images/runtime-controller/Dockerfile --tag
  spacesuit-runtime-controller:wp021-9f1ec26 .`: release build passed in
  134 seconds; image SHA-256
  `6af346abb1ecc736bcca71fbe3867933f514f61294dd939fb24f8ad191e35310`,
  53,185,816 bytes. The wording follow-up changes no Controller source.

The verified package CLI installed the Controller with `radio remote-lifecycle
enable --image spacesuit-runtime-controller:wp021-9f1ec26` and the final Hub with
`radio ensure --image spacesuit-radio-hub:wp021-b0ffe49`. Both report healthy,
running and zero restarts. Hub status is ready/enabled, without a panic lock,
with one provider, one project, two environments, two threads, three attachments
and an empty outbox. Before and after both Hub upgrades, bounded in-memory
comparisons found the same 11 jobs, 11 logical-message records and history
watermarks across all three Radio snapshots, identical Hub routing and retained
Controller records, empty queues/outboxes and no pending runtime mutation.

Actual Slack Web opened New task with Fresh selected and truthful unavailability
because this host has no Fresh registration. Explicit Reuse listed the one ready
environment, showed its one existing task and shared-files notice, and enabled
Create task after selection. Cancel dismissed that form. The final installed
source label and current-YAML explanation were observed directly. No creation
was submitted, worker enabled, model/effort selected or test message sent.
Read-only inspection preserved the compared state and created zero creation jobs.
The final Refresh and Cancel journey likewise preserved all compared records.
The full Ready update/readback and first-reply journeys therefore remain unproved.

The task-owned Linux test container was identified by its exact container ID,
name, image, workspace bind and isolated network and removed after all checks.
Automatic approval review rejected removal of the earlier task-created Windows
package as `blocked by policy`; it was left in the ignored build directory.
The final verified package remains available. No unrelated resource was removed.
The older standalone workspace CLI copy was not replaced; runtime installation
used the verified package CLI directly.

Owner input remains pending for the proposed Delete environment contract expansion
and for the concrete bounded native test: enable this project's Fresh registration
with three total/two running environments, create one Fresh and one Reuse test
conversation, send one harmless prompt in each, and change then restore the new
Reuse task's model/effort. Physical iPhone evidence remains deferred. The complete
interface goal, full native formatting/Settings journeys, remaining lifecycle
cells and aggregate gates remain open.

### 2026-09-08 native Ready handoff and first-message correction

The owner approved selected-environment Delete and the separate replacement of
Ready root-edit timing with one Ready reply. The directly affected canonical
contracts validate; Delete implementation and qualification remain open.
The Ready amendment passed focused schema, trace, coverage and interface
validation, then the full trusted bootstrap at HEAD `b0ffe4974ff07674fdd46c4ebe87db85cfee6461`
against the previously recorded trust base/root: exit 0 in 278,142 ms.

The Hub now commits one precise Ready reply timestamp, retains confirmed
boundaries, and distinctly reconciles a retained root-edit attempt before a
reply or cancellation cleanup. Ambiguous posts permit bounded readback only.
A driver regression reproduced startup Settings notifications being rejected
before thread attachment. Those unsolicited notifications now grant no thread
or settings authority; correlated startup responses establish the new thread.
Recovery also settles an uncertain first message once without replay.

Validation before temporary Settings diagnostics:

- `cargo test --locked --offline -p spacesuit-radio --lib creation_ --quiet`:
  18 passed.
- `cargo test --locked --offline -p spacesuit-radio --all-targets --all-features --quiet`:
  Windows, 349 passed and one existing network-dependent ignore.
- `docker exec --env RUSTUP_TOOLCHAIN=1.94.1-x86_64-unknown-linux-gnu spacesuit-wp021-ready-check /usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/cargo test --locked --offline --target-dir /src/target/pairing-review-linux -p spacesuit-radio --all-targets --all-features --quiet`:
  Linux, 426 passed and one existing network-dependent ignore.
- Corresponding Windows and Linux `cargo clippy` commands with the same package,
  target and feature flags plus `-- -D warnings`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- `docker build --file images/radio-hub/Dockerfile --tag spacesuit-radio-hub:wp021-ready-reply .`:
  passed in 99 seconds. Image SHA-256
  `9d50bb9473c31c85dbe0b56e649ede0e48d764dc33ea46bdef17c961e8ad179e`,
  41,946,308 bytes; the existing verified package installed it with `radio ensure`.

Actual Slack Web showed exactly one Ready reply for the pending Reuse creation.
Its precise message timestamp equaled the durable attachment boundary, with no
creation job or model work remaining before input. The single approved Reuse
prompt then created one thread/turn and delivered the expected final marker in
that same conversation. Other saved work and Controller registrations were
preserved. The original Fresh prompt had completed upstream but failed Radio
delivery before this fix; it was marked interrupted and was never replayed.
That original native Fresh first-message case remains failed, not a pass inferred
from Reuse. Native iPhone qualification remains unproved.

The first native Settings selection did not admit a durable job or show
confirmation. After reopening the modal, the approved temporary change from
ultra to medium and restoration to ultra each showed the confirmed current
effort. A temporary model change from Sol to Terra and restoration to Sol also
confirmed the actual values. The final setting is Sol with ultra effort.
Exactly four Settings jobs joined the one Reuse prompt job; all settled with no
active turn, queue or outbox. Other saved work and Controller/runtime state
hashes remained unchanged. Intermittent clicks still failed before admission.
Bounded diagnostics established that session replay-capacity exhaustion causes
routine connection renewal, discarding the old Settings target and sometimes
leaving its stale selectors visible. The required visible refusal/retirement
correction and native iPhone qualification remain open.

Home exposed controller-added context in the native preview used for its title
fallback. The driver now prefers the first native user text part when history
is available, while an explicit thread name still takes priority. Repeated
unchanged settings, status and name notifications no longer reset activity
time. Focused `cargo test --locked --offline -p spacesuit-radio --lib mission_control_ --quiet`
passed 17 tests. Slack Web showed the corrected owner-text title and advancing
activity age. Routine session renewal still resets the projected activity time;
that recovery case remains to be corrected.

The Ready, startup recovery and initial presentation corrections are committed
as `bfad464ee0210f979ee8aa070336d4891901c3f9`. Complete Windows workspace tests
with the locked/offline/all-targets/all-features command passed 890 tests with
13 existing environment-dependent ignores. The Linux Radio command above
passed 427 with one existing ignore. Strict workspace Clippy on Windows and
Radio Clippy on Linux passed, as did formatting and diff checks. The normal Hub
image built in 96 seconds and was installed for native presentation checks;
temporary diagnostics are still being used for the remaining Settings issue.
Full trusted canonical validation at the committed HEAD passed in 290,445 ms
against the same recorded trust base and enforcement root.

### 2026-09-08 Settings retirement and reconnect activity correction

Commit `5ab56ee` retires the transient Settings view with a visible unavailable
result when its service or authority ends. An authenticated callback from an
already retired view receives the same refusal without a setting job or renewed
authority. Repeated absent-goal snapshots during Codex resume no longer count as
new activity; actual goal removal still does. This follows the upstream
app-server's resume snapshot behavior in its `thread_lifecycle.rs` implementation.

The locked/offline Radio all-targets/all-features command passed 350 tests on
Windows and 427 on Linux, each with one existing network-dependent ignore.
Strict Radio Clippy passed on both venues. The focused native Settings test
passed after its final fixture check; formatting and diff checks passed. The
normal Hub image built in 98 seconds and was installed with the existing package's
`radio ensure --image spacesuit-radio-hub:wp021-settings-verified` command.
Its SHA-256 is `5752a1fde5b7ccdc3b70801eebd4eca2ffa0bf2b05a872ed719989e8099fa262`,
41,936,276 bytes, running as `10001:10001`; temporary diagnostics are removed.

Slack Web displayed confirmed Sol/ultra choices, then automatically removed
them on routine session renewal and displayed the reopen instruction. Refresh
of that retired dialog remained unavailable. Reopening from Home displayed
the confirmed values and current selectors again. The task's activity timestamp
remained the native 05:26:27 UTC setting-update time across reconnect. Compared
Controller/runtime/Hub registrations and every Radio job, logical message and
history watermark digest were unchanged; all queues/outboxes remained empty.
The dialog was closed. Selected-environment Delete, the original failed Fresh
first-message case, physical iPhone checks and aggregate qualification remain
open as described above.


## 2026-09-08 selected-environment Delete implementation and prequalification

Commit `8660ee20dc1bd189bc4f7bb869735b5cb8e2f5b9` implements T010 in 20 existing
source/guide files. The production delta is approximately 1,500 nonblank lines
within the approved estimate, with colocated tests. No process, listener,
persistent store, dependency or source module was added. Canonical artifacts
remain ignored and uncommitted under `spec/README.md`.

Delete uses the closed v3 request and the existing native worker, exact locks,
resource preview and full-removal implementation. Its original claim survives
partial removal and Controller/Hub deregistration. Fresh provider absence is
required before deregistration and completion; a missing native record alone
cannot establish success. The Hub retains only the original result through
route removal and retires it after final delivery settlement. Native Slack
confirmation names the exact environment and its permanent data loss.

Acceptance commands passed:

- `cargo test --workspace --all-targets --all-features --quiet`: Windows 902
  passed, 13 existing environment-dependent ignores.
- `docker exec -e CARGO_TARGET_DIR=/tmp/wp021-delete-target -e RUSTC=/usr/local/rustup/toolchains/1.94.1-x86_64-unknown-linux-gnu/bin/rustc spacesuit-wp021-ready-check cargo +1.94.1 test --locked --offline --workspace --all-targets --all-features --quiet`:
  Linux 976 passed, 13 existing ignores. The initial subprocess test could not
  find its compiler after clearing its environment; selecting the actual
  installed compiler resolved that test-environment failure.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` and
  the same Linux container invocation with `cargo +1.94.1 clippy --locked
  --offline --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.

Meaningful regressions cover v1/v2 receipt preservation, exact frozen claims,
no-effect failure, changed ownership, fresh compute absence, partial cleanup,
Controller deregistration/completion proof, pending/uncertain Hub restoration,
result delivery after route removal, confirmation bounds and cross-purpose,
owner, expiry, capability and generation rejection. Linux live-worker cases
exercise both running Delete with strict native Stop drain and absent Delete
with a fresh Controller observation and actual worker quiescence.

The first final trusted validation rejected an omitted existing helper in the
package ownership declaration. The approved removal flow already owned that
work; the declaration now names `extensions/operations/project.rs` explicitly.
The focused front-door check and full trusted rerun pass. The bootstrap
returned exit 0 in 279,641 ms at this exact commit, using the unchanged trusted
base and enforcement root recorded above.

The clean-source standard Windows package and both standard runtime images
built. Archive layout, both first-party executables, payload hashes and embedded
source revision were independently verified. Archive SHA-256 is
`4e930649bd7b52382b9a42db2f249b5853192ca5adfcae6face69ccdca278455`.
Hub image `spacesuit-radio-hub:wp021-8660ee2` is
`sha256:6b7a1e6ff975a66c306e6284bcf80b48e692e0117a75d785bd723e4cf1904c3a`
(41,972,780 bytes, user 10001:10001); Controller image
`spacesuit-runtime-controller:wp021-8660ee2` is
`sha256:e2d9ce22523c4da1c5619cfece088b77a481a86e62a7664823ca790dac5c6e2f`
(53,259,758 bytes). Matched installation and native Delete proof follow below.

The authorized Fresh synthetic reply was retried once on the normal installed
Settings/Ready Hub. Slack accepted the message at 07:19:52 UTC, then displayed
the exact requested reply at 07:19:58 UTC. The owning journal gained one job
and one logical message; all queues/outboxes were empty and all turns inactive
after settlement. The prior interrupted/uncertain attempt remained unchanged;
it was not replayed. Fresh and Reuse now each have a directly observed reply.
Before deletion, the selected test environment owned one container, two volumes
and one network. Other environment/native/Radio state was captured only as
bounded in-memory hashes for the cancel/delete comparison; no raw corpus was
retained.

### Matched installation and directly observed Slack Delete

The verified Windows payload ran `radio remote-lifecycle enable --image
spacesuit-runtime-controller:wp021-8660ee2`, `radio ensure --image
spacesuit-radio-hub:wp021-8660ee2`, and the existing foreground `radio fresh
enable` worker. Both running image identities match the verified builds; both
services are healthy with zero restarts. Before any Delete input, compared Hub
routing, Controller registrations/receipts/runtime records, and all 18 retained
Radio jobs and logical-message records matched the settled post-Fresh baseline.
All queues and outboxes were empty and no turn was active.

The native Slack confirmation named the exact selected environment and the
permanent loss of its workspace, Codex history and contained tasks. Cancel
created no lifecycle job or receipt and changed none of the compared state,
native state hash or owned resource counts. A new Delete control opened a fresh
confirmation for the same task-created environment; it was confirmed once.
Slack published the request at 07:29:39 UTC and the sole final reply at
07:29:53 UTC on 2026-09-08, visibly stating that the environment and its owned
data were permanently removed. Home then showed the two remaining environments
and no tasks from the deleted environment.

Bounded read-only checks of Docker label inventories, native records, Hub and
Controller state, and the exact SSH identity established zero remaining selected
containers, volumes or networks; absence of the native state and journal, Hub
environment/profile/thread/attachment records, Controller environment/profile,
and SSH identity/staging file; and one authoritative `deleted` receipt with no
pending mutation. The original Hub result retired after successful final Slack
delivery. The project and provider remain registered. Both other environments'
native-state hashes and container/volume/network identity hashes match before
deletion. Their three Radio cores, 11 jobs, 11 logical-message records and
history watermark digests also match; all queues/outboxes remain empty and all
turns inactive. The project default and notification policy remain unchanged
in Slack. The temporary result-inspection tab was closed, preserving the
existing user draft. Reopening the project refreshed Controller availability
and showed exactly two registered environments with current lifecycle controls.

This directly proves idle selected-environment Delete and cancellation on the
Windows/Docker/Slack Web venue. Active-turn interruption, pending/uncertain
presentation, partial removal and crash recovery are supported by the separate
deterministic/live-worker tests above, not by this fast idle native run.
Physical iPhone and macOS, the remaining integrated lifecycle matrix,
provider-v4 conformance, strong-network phone journeys and complete native
formatted-reply qualification remain unproved. No aggregate G8R, G10 or final
G9 gate is accepted by this increment.

The three final commits are pushed to the existing branch. PR 78 now names the
final interface behavior and records current validation and open qualification
cells at `8660ee20dc1bd189bc4f7bb869735b5cb8e2f5b9`. The tracked worktree is clean;
canonical artifacts remain local and ignored. After verifying its exact
identity, image and sole workspace bind, the task-owned Linux test container
was stopped and removed. The matched Hub, Controller and native foreground
Fresh/Delete worker remain running for the enabled product workflow.

### Native launch after external container removal (2026-09-08)

The owner reported failed `spacesuit launch` after intentionally removing the
old container and explicitly requested a fix, a PR and merge after verification.
The project-local executable first proved stale; replacing it with the verified
PR-78 package exposed the separate recovery defect. Common native activation
had recreated compute at environment generation 2 while its confirmed
Controller registration still referenced the removed generation-1 Docker ID.
Both retained storage identities matched; Controller observation failed on
the obsolete compute identity.

Commit `1cbcd60bdc4f9e47db15151414186d1d2c39f5cc` changes only CLI `radio.rs`
and `runtime.rs` with colocated tests. It validates the retained route before
quiescing it, uses the exact older registration fences for existing Controller
deregistration, and commits the acknowledgement before normal replacement
registration. An interrupted older import retains both existing fences.
Unconfirmed or conflicting deregistration never clears the native registration.
Current-compute registrations retain the normal observation path.
No process, store, state field, public interface or dependency was added.

Validation and observed outcomes:

- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows 904 passed, 13 existing environment-dependent ignores.
- `docker exec --env SPACESUIT_SOURCE_REVISION=1cbcd60bdc4f9e47db15151414186d1d2c39f5cc --workdir /tmp/wp021-relaunch-source spacesuit-wp021-relaunch-check cargo +1.94.1 test --locked --offline --workspace --all-targets --all-features --quiet`:
  Linux 978 passed, 13 existing ignores. The writable checkout came from
  `git archive` of this exact commit. An earlier read-only source mount failed
  existing projection fixtures; the normal writable checkout resolved that
  test-environment failure. The existing locked completion crate was copied
  from the host cache. The pinned Linux Clippy component was obtained from the
  official Rust distribution, checksum-verified and installed only in the
  disposable test container.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  and the corresponding Linux command above with `clippy` replacing `test`
  and `-- -D warnings` replacing `--quiet`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- Full isolated trusted bootstrap validation passed before implementation at
  `43d19e5` (264,895 ms) and after implementation at exact `1cbcd60` (283,540 ms),
  with the unchanged trusted base, enforcement root and bootstrap invocation
  recorded above. Initial branch-name failures were resolved by preserving the
  merged branch and using the canonical WP-021 branch name; no validator or
  policy was changed.
- The standard `packaging/windows/package.ps1` produced the clean-source
  Windows package in `target/wp021-relaunch-package-1cbcd60`; archive SHA-256
  is `d21dc4785201f3f0ab68f6c1f679169509faa8d120ff455ceb9d859d11eec24f`.
  Manifest hashes and CLI source revision were verified, and the actual
  project-local executable was atomically updated with its previous verified
  version retained as a task-owned rollback copy.
- Two actual `spacesuit launch` runs returned environment, Slack Radio and
  remote lifecycle ready. The Controller independently observed running
  generation-2 compute and app-server process generation 3 with retained
  workspace/Codex storage. The second launch reused that compute and process.
  The original workspace revision and clean status were unchanged, all 69,506
  bytes of the pre-existing saved Codex history were preserved, and the other
  environment's native and Controller state hashes remained unchanged.

This proves the reported native recovery case and its focused deterministic
boundaries. It does not accept the separate outstanding package/platform gates.

PR 79 was opened for the two source files, verified at exact head `1cbcd60`,
and merged with the owner's authorization at 2026-09-09 05:21:59 UTC as squash
commit `77c74dfb2e806097a3412cc934173eb85cc58fa2`. The merged source tree matches
the verified build source exactly. The tracked worktree remains clean, the
canonical amendment and evidence remain local/ignored, and the verified
task-owned Linux test container was stopped and removed with its host source
bind retained. No manual step remains for this native recovery fix.

## Slack text-file qualification (2026-09-18)

Result: the Slack file-mode correction passes its automated checks and live
acquisition, but end-to-end inbound attachment acceptance still fails at
repeated environment staging. G8R, G10 and G9 remain open.

Slack reports ordinary uploaded text files and native text snippets with
`mode: snippet`. The adapter previously admitted only `hosted`, rejecting
these files before durable acquisition. Implementation
`8a9edbf098642cc12ba465568a831082ce48dc15` admits both modes while preserving
owner/route, external-file, MIME, download-origin, size and content checks.
No interface, authority, dependency or persistent state changes in this fix.

- The expanded normalization regression failed before the correction with
  `ProviderAttachment`, then passed for both supported file modes. It also
  rejects external/post/unknown/missing modes, external files, executable MIME
  and unapproved download hosts. The history regression now covers a snippet.
- `cargo test --locked --package spacesuit-radio --lib slack_transport::tests`:
  70 passed. `cargo fmt --all -- --check` and strict workspace Clippy passed.
- `cargo test --locked --workspace --all-features --quiet`: 974 passed, zero
  failed, 16 explicitly ignored external-runtime cases.
- `docker --context desktop-linux buildx build --load --platform linux/amd64
  --provenance=false --file images/radio-hub/Dockerfile --tag
  spacesuit-radio-hub:wp021-slack-attachments-amd64 --label
  org.opencontainers.image.revision=8a9edbf098642cc12ba465568a831082ce48dc15 .`
  passed. The resulting local Hub manifest is
  `sha256:d3889238f10a1daecb58276f044fd9aba62153b632f5f68595515ed22ff6f34f`.
  Trivy 0.70.0 reported zero high/critical vulnerabilities and zero secrets.
- `spacesuit radio ensure --image spacesuit-radio-hub@sha256:d3889238f10a1daecb58276f044fd9aba62153b632f5f68595515ed22ff6f34f`
  passed with the merged-main Windows CLI. Hub status was ready; every prior
  project network membership and other running container was preserved.
- A new synthetic 64-byte text snippet submitted through Slack Web was
  downloaded, verified and staged in the exact qualification environment.
  An independent private oracle confirmed exact content. The job stayed
  queued with one attachment and no driver command, and no final reply arrived.

Acquisition stages the file once, and queued dispatch calls `ensure_attachments`
to stage it again. The environment's existing `OwnedFileStore` rejects an
already-existing destination, including identical bytes; its collision test
explicitly asserts that behavior. The second staging therefore cannot complete
under the current endpoint behavior. A Hub restart also loses its in-memory
attachment mapping, so merely skipping a known mapping does not establish
recovery. The owner subsequently authorized verified restaging and the required
session version migration. The implementation and remaining native failures
are recorded below.

## Verified attachment restaging and migration (2026-09-20 UTC)

Result: clean Windows/Linux builds, live inbound files before and after Hub
restart, and coordinated local AMD64 rollback/re-upgrade now pass. The clean
artifact qualification below supersedes the earlier failed attempts and shared
Cargo-target counts recorded in this section. T015's available local checks are
complete; no G8R, G10 or G9 acceptance is claimed.

The canonical amendment passed full trusted validation at
`ca560a776f22061e09562e17d409217b9629bda1`, against
`c57d67785bde3a5e5fe23011f8924edd73161364`, before implementation (exit zero,
381312 ms). Production implementation is `ba6e1c0f80118f29ee04d491a17f2129db176863`;
`1f9fc42da9bac3441a521a95672926f25437520a` only shortens the Linux special-file
test fixture's initial Unix socket path before renaming it to the tested path.

- `cargo fmt --all -- --check`,
  `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
  and `cargo test --locked --workspace --all-features --quiet` passed on
  Windows: 979 tests passed, zero failed, 16 external-runtime tests ignored.
- Linux `cargo test --locked --package spacesuit-agent-session` and
  `cargo test --locked --package spacesuit-radio --lib` passed in the existing
  official Rust 1.94.1 image: 487 passed, zero failed, one external-runtime test
  ignored. The exact owned test container was removed after successful exit.
- Tests cover fresh request IDs and reconnects after lost staging responses,
  verified reuse and read-only sealing, retained writable files, byte changes,
  links, special files, directory replacement, concurrent file replacement,
  wrong session versions, durable visible failure and transport recovery with
  one eventual agent dispatch. No app-server request is replayed by staging.
- Local `docker --context desktop-linux buildx build --load --pull=false
  --platform linux/amd64 --provenance=false` builds passed for both Dockerfiles
  at `1f9fc42`; the base selected `CODEX_RELEASE=tags/rust-v0.155.0`.
  Local image IDs are
  `sha256:657cc06f1c2273decdfcbe38377cef2fe29c7c27526423033ba2d89df8f64b8f`
  (base) and
  `sha256:ef2f7cb8f06c85adf910f0494086c32a750442b82f94ab3cc09a146223d17320`
  (Hub). These are local AMD64 results, not published or ARM64 qualification.
- Trivy 0.70.0 with `--image-src docker --scanners vuln,secret,license
  --severity HIGH,CRITICAL --ignore-unfixed=false --exit-code 1` reported zero
  high/critical vulnerabilities and zero secrets in both images. Both combined
  scans exited one because the license scanner classifies included GPL/LGPL
  packages as restricted. Complete license review and notices remain open.

Native `spacesuit radio ensure --image spacesuit-radio-hub:wp021-session-v2-amd64`
and the task-owned project's `spacesuit launch --rebuild --format json`
completed. The existing workspace sentinel retained its exact SHA-256, and the
original Codex rollout remained present with the same byte count. The original
64-byte Slack attachment job and descriptor remained queued with no driver
command or duplicated turn; Slack Web still showed no corresponding reply.

The native launch reported `OPS_PROVIDER_CONTRACT_MISMATCH` for remote lifecycle.
The queued Radio core retained its earlier plan fingerprint while the registered
environment had a different fingerprint. `RadioCore::rebase_runtime_target`
rejects authorization changes while admitted work is waiting. Returning the
build preference to its original value did not restore that original fingerprint
or resume the job. No persisted state, generation fence or queued authorization
was edited to bypass this check.

The previous Hub image was restored through `radio ensure`. A native rollback
launch selected the original base image and preserved the workspace sentinel and
Codex rollout, but exited with `OPS_PROVIDER_CONTRACT_MISMATCH` before complete
runtime readiness. `recover inspect` reported no pending recovery actions.
Matched-image installation alone therefore does not establish successful
rollback. Other user container IDs/images and the Runtime Controller container
remained unchanged. These failures require completion before live attachment
acceptance or deployment readiness can be claimed.

### Pending credential recovery after rollback (2026-09-20 UTC)

The native rollback failure was reproduced in a regression: registration had
left the generation-2 credential replacement pending when rollback advanced
compute to generation 3. Launch ignored that recorded successor because its
observed generation was older, then attempted a third replacement. The durable
transition correctly rejected that conflicting rotation.

Launch now resumes the exact recorded pending successor across a later compute
generation. It installs that key with the current generation and retains the
previous key until both Hub and optional Controller registration settle. An
ordinary completed credential is still selected only for its recorded
generation; unrelated replacements and crossed retirement remain rejected.
This uses the existing operation record and accepted launch recovery contract;
there is no new field, protocol, dependency or authority.

- `cargo test --locked --package spacesuit-cli radio_credential -- --nocapture`:
  four passed. The new regression failed before the correction and now proves
  serialized recovery, exact successor selection, generation advancement and
  exact retirement after an interrupted replacement followed by rollback.
- `cargo fmt --all -- --check`, strict workspace Clippy and
  `cargo test --locked --workspace --all-features --quiet` passed: 980 tests
  passed, zero failed, 16 external-runtime tests ignored.
- `cargo build --locked --package spacesuit-cli --bin spacesuit` passed. A
  separate task-owned copy of this native debug candidate ran
  `launch --project <qualification-fixture> --format json` against the restored
  local v1 images. It exited zero and reported environment and Radio Ready,
  retaining environment generation 3 and app-server process generation 5.
  The 15-byte workspace sentinel retained its previously recorded SHA-256.

Remote lifecycle still reports `OPS_PROVIDER_CONTRACT_MISMATCH`. A read-only
Controller inspection confirms the previously reported Fresh creation remains
pending at attempt 3 with an Uncertain, non-retryable receipt. The Controller's
existing pending-mutation guard rejects ordinary profile registration in this
state. The prior key therefore remains retained, as required. No pending record,
retry limit or generation fence was changed. The original attachment is still
queued without a driver command or active turn; authorization-plan migration,
Fresh reconciliation and full matched-image recovery remain unproved.

### Interrupted Fresh creation recovery (2026-09-20 UTC)

The Windows qualification creation retained its exact compute and workspace,
but native checkpoint resolution rejected retained resources. Reopening a
provider also lost the previously recorded source checkpoint. Native recovery
now restores that plan, verifies retained ownership and the original plan
digest, and preserves the recorded commit when the remote branch moves.

The environment record still named attempt 1 while the protected operation
journal named attempt 3. An explicit local launch now uses the latest matching
journaled claim after observing the original compute, workspace and Codex
storage. It allocates neither a new creation nor another remote retry. Crossed
source, request, operation, host, target, ownership and attempt identities are
rejected. No wire contract, persistent field, dependency or process was added.

The candidate's native `spacesuit launch --project $registeredProject --session
fresh-890aa5c60705405768e154a48ed69aa8 --format json` exited 0. The Controller's
receipt for the current attempt records `created`, attempt 3; claimed attempts
remain exactly `[1, 2, 3]`. Its pending mutation is clear and native registration
is confirmed. The original container and image were retained at environment
generation 1, and the app server started at process generation 1. Workspace
HEAD and a 42-byte task-owned sentinel remained unchanged. Every other running
container retained its original identity and image. The installed normal CLI
was not replaced by this isolated development candidate.

Slack Web then exposed a separate presentation gap: the Hub stopped observing
an uncertain creation after retries were exhausted. Its coordinator now polls
the same saved request and idempotency key. A persisted third-attempt regression
fails before this change and passes after it: a later exact `created` receipt
advances the same job to Connecting without another attempt, attachment,
Codex thread or model turn.

A local AMD64 development Hub image, built from this source over the existing
Wolfi runtime image, then changed the original Slack Web conversation from
uncertain to Ready. Before ordinary input, it had one blank attachment and no
Codex thread. The first subsequent message read only the retained sentinel;
Slack returned its exact text, 42-byte count and independently matching SHA-256.
The same creation produced one Codex thread and one succeeded job, with no
active turn or remaining creation job. The sentinel and every environment
container remained unchanged. The previous Hub image was restored after this
test. The local development image is not a frozen release artifact.

Validation:

- `cargo test --locked --package spacesuit-cli fresh -- --nocapture`:
  9 passed. `cargo test --locked --package spacesuit-provider-docker --lib
  --quiet`: 173 passed, one existing ignore. Both checkpoint regressions and
  the latest-journaled-attempt regression were first observed failing.
- `cargo test --locked --workspace --all-targets --all-features --quiet`:
  Windows 976 passed, 16 existing ignores. The same command with `--offline
  --target-dir /src/target` in the existing Linux test container passed 1,068
  tests with 16 existing ignores.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D
  warnings` passed on Windows and, with the same offline/target arguments,
  Linux. `cargo fmt --all --check` and `git diff --check` passed.
- Linux `cargo test --offline --locked --target-dir /src/target --package
  spacesuit-radio --lib uncertain_fresh_observation -- --nocapture`: failed
  because no observation was queued before the fix; passed after it.
- Full trusted preimplementation validation passed at base `ac61b54`
  (371,471 ms). The PR records final canonical validation against its immutable
  head. Release artifact qualification remains separate.

This increment does not accept G8R, G10 or G9. The remaining interruption and
deletion cells, client handover, physical platform matrix and release gates
remain open.

### Primary-storage image replacement recovery (2026-09-20 UTC)

The session-v2 candidate passed image-owned Codex 0.155.0 inspection. Native
launch failed later while retiring the previous Controller registration:
`retained_resource_lineage_matches` required the old primary's exact receipt
for container-local workspace and Codex storage. Image replacement changes
that receipt even when the provider preserves the environment's ownership
lineage and transfers its data.

The existing predicate now checks the compute lineage and compares optional
independent volume proofs exactly. Project, environment, workspace, nonce,
provider, target, network, ingress and consecutive-generation fences remain
enforced. No interface, durable field, process or dependency was added.

- The new provider regression first failed at exact registration retirement,
  then passed for primary-only storage and both mixed primary/volume modes.
  It rejects crossed owners, nonces, providers, workspace identities and
  volume proofs, as well as the current or a skipped generation. Reopening
  after retirement proves idempotent absence without deleting compute.
- Windows `cargo test --locked --package spacesuit-provider-docker --lib
  --quiet`: 174 passed, one existing ignore. Full `cargo test --locked
  --workspace --all-targets --all-features --quiet`: 980 passed, 16 existing
  external-runtime ignores. Strict workspace Clippy, formatting and diff
  checks passed.
- The same full test command with `--offline --target-dir /src/target` in
  the existing Linux test container passed 1,072 tests with 16 existing
  external-runtime ignores. Strict Linux workspace Clippy also passed.
- A local AMD64 development Controller image containing this correction,
  `spacesuit-runtime-controller:wp021-primary-storage-recovery-amd64`, has
  image identity
  `sha256:45ac52c295c1ae84f19db0721bc1e4db63287c0805f5a11d7143b359e67b9027`.
  Native `radio remote-lifecycle enable --image` completed with no active
  Radio turns or pending Controller mutation. This is a development test
  artifact, not a frozen release package.
- Native `launch --project $qualificationProject --format json` then exited
  zero with Radio and remote lifecycle Ready, environment generation 4 and
  app-server generation 6. Both credential and Controller registration were
  confirmed. The original 15-byte workspace sentinel retained SHA-256
  `d3f12501d1afb47c000025de95b3d7bd4797a5478df8dea75ee3d7d3f44fbaaf`.
  Every other environment container retained its identity and image.

Full rollback is still failed qualification. Two qualification checkouts shared
one project identity; subsequent replacements advanced native state to
generation 7 while the Controller retained generation 5. The existing strict
successor fence correctly refused that request. The prior Hub image was
restored, and the exact generation-5 Controller registration was retired
through its existing local administration operation to recover the task-owned
fixture. This manual recovery does not establish automatic rollback. The
original Codex rollout remained present at its previously recorded 93,871
bytes, and the workspace sentinel remained intact.

The original attachment is beyond its fixed 24-hour expiry and remains queued
under its earlier authorization plan. Its expiry and authorization were not
changed to obtain a pass. Visible settlement of that retained job, a fresh live
attachment, repeated staging and complete upgrade/rollback remain open.
PR #106 stays draft; no G8R, G10 or G9 acceptance is claimed.

### Interrupted image replacement ordering (2026-09-20 UTC)

Native activation now settles an unfinished image replacement before a further
image change can run `EnsureWorkspace`. It freshly observes the retained owned
resources, fences and quiesces the exact older Hub route, obtains the existing
Controller `ReleaseEnvironment` acknowledgement and persists that absence
before allowing another replacement. Controller-owned inventory and the
immediate-successor and ownership checks remain unchanged. A refused or lost
acknowledgement leaves the original native record intact and stops activation.

An unchanged image, a recorded process or a pending Fresh claim retains its
existing reconciliation path. In particular, a lost startup reply during an
ordinary reconnect does not introduce a Controller dependency. This increment
changes only the existing native runtime/Radio helpers and their regression
coverage; it adds no interface, durable field, service or dependency.

- `cargo test --locked --workspace --all-targets --all-features --quiet` passed
  on Windows: 980 passed, zero failed, 16 existing external-runtime ignores.
  The same command with `--offline --target-dir /src/target` passed in the
  existing Linux test container: 1,072 passed and the same 16 ignores.
- Strict workspace/all-target/all-feature Clippy passed on both platforms;
  `cargo fmt --all -- --check` and `git diff --check` passed. The expanded
  regression covers refused or missing release acknowledgements, durable
  retry with confirmed absence, an Unregistered cache, unchanged-image
  reconnect, an already recorded process and pending Fresh ownership.
- A development native CLI built from this increment launched the local
  session-v2 base on the task-owned fixture. The test terminated only that
  launch process after native generation 9 was durable, before any process
  generation was recorded; the Controller still owned generation 8. Selecting
  the original image and running ordinary `launch --project
  <qualification-fixture> --format json` then exited zero in 67.39 seconds with
  environment generation 10, process generation 11, Radio Ready and remote
  lifecycle Ready. Direct Controller health agreed with both generations.
  No manual retirement or persistent-state edit was used for this recovery.
- The original base digest `7698a9558f1e883e9d2f1b2442b8e492903bd14a6d1a5864fd942038a9ba0463`
  was restored. The 15-byte workspace sentinel retained the SHA-256 recorded
  above, the retained rollout remained 93,871 bytes, and every other running
  container retained its identity and image.

An earlier harness attempt rewrote the generated Compose environment file's
line endings and failed before the intended checkpoint. Correcting that
task-owned file restored ordinary native launch; the attempt is not counted
as interruption evidence. No product ownership check was relaxed for it.

This proves the interrupted image-replacement/rollback cell before app-server
startup. It does not prove complete coordinated Hub/session-v2 migration,
expired-job settlement, live inbound-file delivery or release-artifact
rollback. Those cells and PR #106 remain open; no release gate is accepted.

### Expired undispatched input recovery (2026-09-20 UTC)

The retained attachment had exceeded its original 24-hour spool expiry while
remaining Queued. Recovery previously rejected its changed authorization plan
before settling expiry; ordinary pumping returned an expiry error without
removing the queued job. New regressions reproduced both failures.

The controller now settles expired AttachmentPending, Authorized and Queued
input under its original route before runtime rebasing. It durably stages the
existing pre-dispatch Rejection without a command identity, commits Expired
with the pending presentation, and then removes owned input. Dispatched work
still requires outcome reconciliation. Unexpired work still prevents an
authorization change, and native Settings retains its specific expiry result.
No interface, durable field, process or dependency was added.

- Five regressions cover delivery and repeated recovery, the outbox/core crash
  boundary, failed output persistence, retention of an active turn, and refusal
  to rebase while another unexpired input waits. Full Radio unit tests passed
  372 runnable tests with one existing ignore.
- The initial shared-target runs reported 985 Windows tests and 1,077 Linux
  tests with 16 existing runtime ignores each. They did not establish the
  current source candidate: the clean builds below supersede those totals and
  the associated shared-target Clippy results.
- A local development Hub image containing the tested correction,
  `spacesuit-radio-hub:wp021-expired-ingress-amd64`, has identity
  `sha256:5e3658ae350665850b027e73d9387e6b56bafdb5fad717ffa15bd27c69166e1a`.
  The original queued Slack attachment became Expired with no command, an
  empty queue and no active turn. Slack Web displayed its rejection and the
  instruction to submit the input again. Its expiry was not extended.
- Matched local Hub/base activation exited zero in 50.30 seconds, reporting
  native, Radio and remote lifecycle Ready at environment generation 11 and
  app-server generation 12. The workspace sentinel retained its original
  15 bytes and SHA-256. However, the Hub subsequently fenced the route
  unavailable and a fresh synthetic Slack file did not reach an agent turn.
  A repeated native launch also reported Ready without recovering that route.
  The later diagnostic build identified a stale v1 client dependency in the
  locally overlaid Hub binary even though its source declared session v2.
  The environment correctly refused that incompatible peer. The clean build
  and successful retained-thread recovery below supersede this failed attempt.

The expiry cell is proved without extending the input's lifetime. Its later
fresh-file and migration checks are recorded next; no release gate is accepted.

### Clean artifact and live migration qualification (2026-09-20 UTC)

Source candidate: `7be6475041d93b6bf833a2fafb715919a5eef5d2`, based on merged main
`94f2e7127b982ba89f6fa20322bfd432bc1be322`. Full trusted canonical validation
passed for that exact pair (367,227 ms). Formatting and diff checks passed.

The reused local Cargo targets had retained older dependency/test artifacts.
A diagnostic Hub announced session 1.0.0 while its source declared 2.0.0.
Fresh source and target directories produced the current test inventory and a
working v2 Hub. Earlier shared-target totals in this migration section are
historical observations, not complete checks of their purported candidate.
The production Dockerfiles do not use this local shared-target overlay method.

- Windows, with fresh `CARGO_TARGET_DIR=target/qualification/session-v2/windows-clean-7be6475`:
  `cargo test --offline --locked --workspace --all-targets --all-features --quiet`
  passed **988** tests with 16 existing external-runtime ignores.
  `cargo clippy --offline --locked --workspace --all-targets --all-features -- -D warnings`
  and `cargo build --offline --locked --package spacesuit-cli --bin spacesuit`
  passed. Native checks used a separate copy of that executable.
- Linux, from an archive of the exact candidate and fresh
  `--target-dir /src/target/expiry-clean-build-7be6475`: the same full offline,
  locked test command passed **1,083** tests with 16 existing external-runtime
  ignores. Strict workspace Clippy and the `spacesuit-radio-hub` build passed
  with that target directory. These results verify all cumulative corrections.
- The clean development Hub image is
  `spacesuit-radio-hub:wp021-expiry-clean-amd64`, identity
  `sha256:419785a53312d4e9d9f304e94585d942e69ddbbeca195564738cf8f2598cb9d3`.
  With a freshly updated database, Trivy 0.70.0
  `image --image-src docker --scanners vuln,secret --severity HIGH,CRITICAL`
  reported zero high/critical findings and zero secrets. This scan of the
  compiled image does not complete Rust dependency or license qualification.

Slack Web supplied a new text file after the original input expired. Recovery
admitted it exactly once; the agent returned its exact 65 bytes and SHA-256
`070ef2070ecc03f72ac7da74b07ac55ab23d9eea1f568d0397218b117466d919`.
After native `radio stop` and `radio ensure --image` restarted the clean Hub,
the completed job remained unchanged. A second real Slack file returned its
exact 62 bytes and SHA-256
`a18ac8c20f0b9c602d4cc42225ef4dfbcad420ee6551de0ab1fcc58d14e677c4`.
Both visible results matched independent local byte/hash oracles. Each file
produced one successful job/command; acquisition and dispatch restaged the
same verified file. Restart did not replay the first turn or expired input.

Coordinated migration paused Radio, installed matching Hub/base peers, resumed
locally and ran ordinary native `launch --project <qualification-fixture>
--format json`. Launch while intentionally paused reported `RAD_DISABLED`.
Matched v1 rollback reached environment/process generations 12/13; clean v2
re-upgrade reached 13/14. Both reported native, Radio and remote lifecycle
Ready. The original Slack conversation completed one read-only turn after
each transition on the same Codex thread. Its eight jobs ended as seven
Succeeded and the one original Expired input, with no active turn or replay.

The 15-byte workspace sentinel and its SHA-256 remained unchanged. The original
129,443-byte Codex history prefix retained SHA-256
`7d75e1ac223de662ec27e543bfd30fd60f47fa138d66524ac4de5fe2eb3e9652`;
new turns appended to that history. Five other containers, including the
Controller, retained their identities and images. No manual Controller
retirement, authorization edit, history reset or generation bypass was used.

The first rollback resumed through the existing local Hub administration
operation after public `radio enable` failed. Re-upgrade reproduced
`OPS_INVALID_REQUEST` from the installation lock; a contemporaneous Windows
snapshot found another qualification executable using that lock. After the
competing operation released it, the unchanged public `radio enable --image`
command succeeded and ordinary launch completed. This is bounded evidence of
current contention, not an explanation of closed issue #93 or a claim of
automatic contention recovery. The earlier native-enable failure is not
counted as a successful command.

These are local development artifacts on Windows/Docker Desktop AMD64. ARM64,
physical Macs, the remaining lifecycle/client matrix, signed packages, license
notices, public distribution and frozen release-artifact qualification remain
open. This result does not accept G8R, G10 or G9.

### Unavailable conversation isolation (2026-09-20 UTC)

The primary environment accepted session authentication, initialization and
configuration reads, but rejected reads/resume of one retained conversation
whose original rollout was absent. The historical cause remains unknown. A
valid rejection of that exact conversation now retains its failure context
inside the existing `RAD_DRIVER_SESSION` error instead of fencing the whole
environment. Malformed or uncorrelated replies, initialization, identity and
transport failures retain their existing protections. No replacement thread,
history reconstruction, public interface or persistent format was added.

- Trusted full canonical validation passed before implementation at
  `b7d914afaca3ce691c5be6e84f38989f5fb8e1e5`, against main
  `c28d186e4b043447922f28fbd45d15071080599f` (372,096 ms).
- `cargo test --offline --locked --workspace --all-targets --all-features`
  passed 993 Windows tests at `d40e2ef055fc4a96711d4a33af2d6e01a358d7b7`
  and 1,089 Linux tests at `70cb835d4e84f761fa8f1f034e59169c159e2826`,
  with 16 existing external-runtime ignores each. The latter changes only
  the Unix test's default-environment setup. Strict workspace/all-target/
  all-feature Clippy passed on both platforms; formatting and diff checks
  passed. Regressions cover redaction, response correlation, malformed replies,
  transport failures, exact retained active/queued work and admission after
  Hub recovery.
- The local development Hub built from `70cb835` has image identity
  `sha256:9aac34e4ce68601a38077004a93611714394845d74972c8711e1e956a4e21677`.
  Trivy 0.70.0 `image --image-src docker --scanners vuln,secret --severity
  HIGH,CRITICAL` reported zero high/critical findings and zero secrets.
- Live Slack qualification used the existing owned project and matching v2
  peers. One test conversation's 70,477-byte rollout was temporarily moved
  without changing its bytes. Native `stop --environment <fixture-id> --format
  json` and `launch --project <fixture> --format json` restarted compute at
  environment/process generations 15/17. Mission Control showed that task as
  Unavailable while the environment remained Ready. Its original thread and
  completed job remained present, without a replacement or replay.
- A new conversation completed a real workspace read while the first history
  remained absent. After public `radio stop` and `radio ensure --image
  <candidate>` restarted the Hub, that second conversation completed another
  read on the same thread. Both visible Slack replies returned the existing
  15-byte sentinel and SHA-256 recorded above; its two jobs were Succeeded,
  with no active or queued work. The first task remained visibly Unavailable.
- The moved history was restored exactly, retaining SHA-256
  `944c20774ecee1a0755710a9461bd380f0ecce564db7a79e2cbb0027d9a18783`.
  Restoring the prior matched image pair preserved that history prefix and
  the workspace sentinel, and native launch reported all readiness states at
  generations 16/18. The fixture Compose file was restored byte for byte.
  Primary, Fresh and Controller containers retained their identities/images;
  exact local re-registration restored the unchanged Fresh route after its
  deliberate mixed-version exclusion. The original unavailable-route set was
  restored, including the absent removed environment.

Public enable encountered `OPS_INVALID_REQUEST` while an observed background
SSH reconnect held the installation lock; it succeeded after that operation
ended. This does not establish automatic contention recovery or explain closed
issue #93. The missing primary historical rollout remains unresolved. This
bounded local qualification does not close the remaining lifecycle/client,
physical-platform, supply-chain or frozen-release gates.

### Active native client continuity (2026-09-20 to 2026-09-21 UTC)

TC-ACC-RADIO-003 qualification on merged main
`3ae02eaa0cd5d459a0fe64ec8ddc01c7d4c6d245` reproduced two failures. A second
native `launch --connect` interrupted the running Radio turn before its Codex
client connected. Compute and app-server generations stayed unchanged; only
the observation-derived plan fingerprint and Radio route generation changed.
An idle repeated launch changed those same two fields. The older CLI then
exited with `OPS_DESTRUCTIVE_REFUSED` after another client had recorded
compatibility. These current failures do not identify the cause of issue #93.

The correction reuses the accepted realization only after fresh compilation,
matching Docker evidence, exact input/ownership/projection checks and discovery
of the same running app-server. Changed inputs, rebuild, incomplete recovery
and strong-network launch retain guarded activation. Compatibility recording
rereads state under the existing lock and permits only compatibility metadata
and its timestamp to differ; all other state and the operation record must
match. No interface, persistent field, process or dependency was added.

Source and automated evidence:

- Full trusted canonical validation passed before implementation at
  `70949c4a90ef221e6bddb445a91aae8d14a5534e`, against main `3ae02ea`
  (375,032 ms).
- Live-replay implementation: `2bf8514537459ae736ea13a7cbcd05a41414fa83`.
  Windows `cargo test --offline --locked --workspace --all-targets --all-features`
  passed 995 tests. Linux `cargo test --locked --workspace --all-targets
  --all-features` passed 1,091 tests. Each retained 16 existing external-runtime
  ignores and had zero failures. The Linux run used an archive of the exact
  candidate; the build log confirms recompilation of all five first-party
  crates from that source.
- `cargo clippy --offline --locked --workspace --all-targets --all-features
  -- -D warnings` passed on Windows and Linux. Formatting and diff checks
  passed. Regressions cover changed inputs, incomplete runtime, overlapping
  compatibility observations and refusal after lifecycle/process changes.
- The native release build reports `qualification-0.1.0-2bf851453745`, with
  executable SHA-256
  `912221130d2241646dfc76f82557f9d7bc158d59fca0e1e586a6ffd149dd0381`.
  Live checks used that separate executable, official native Codex 0.153.4,
  environment Codex 0.155.0, and the local v2 Hub/base already qualified above.

Live Slack Web and official CLI replay:

1. Attach the first CLI with `launch --project <fixture> --connect --
   --no-alt-screen resume <retained-thread>`. Start a synthetic 180-second
   task from the existing Slack conversation and observe its exact running
   turn in authoritative state.
2. During that turn, run `launch --project <fixture> --format json`, then
   attach a second CLI using the same connection command. Both launches
   succeed. The original active turn, job, plan, writer fence, environment
   generation 18, app-server generation 20 and route generation 29 remain
   unchanged. The complete route digest remains
   `231eab1992c7553e329bf464d55fe9e81276e6b1cca33ba895155ece7a46b4f4`.
3. The original turn succeeds once. Both CLIs and Slack visibly show
   `CONTINUITY-COMPLETED` with the exact workspace sentinel bytes/hash. The
   job count remains eight, with no active or queued work and no replay or
   additional interrupt job.
4. Start a separate 30-second read from the second CLI. While authoritative
   state confirms that turn is running, exit the older CLI with `/quit`.
   It exits zero; the second client continues and completes. Slack and the
   remaining CLI both display `HANDOVER-AFTER-CONNECT`, the same 15-byte
   sentinel and its SHA-256. The remaining CLI then exits zero. No Radio
   input job was created for that native turn and the route remains unchanged.

A separate bounded lifecycle check on main `3ae02ea` also passed. Mission
Control Stop interrupted an active 300-second Radio task before stopping its
owned container: the authoritative abort was recorded at 23:15:56.965 UTC and
compute stopped at 23:15:59.213 UTC. The stopped-retained receipt preserved
workspace and Codex storage. Slack Restart retained the same container,
advanced environment/process generations from 17/19 to 18/20, and a new reply
completed on the original thread with `STOP-RESTART-RESUMED` and the unchanged
sentinel. The interrupted task was not replayed. A separate native-started
turn was interrupted by Slack's exact control and the CLI displayed the
interruption. These observations do not complete the queued/uncertain/crash
ordering matrix.

After both clients exited, all seven retained cores had no active or queued
work. Public `radio stop`, `radio ensure --image <prior-hub>` and `radio enable
--image <prior-hub>` succeeded. The fixture's original Compose bytes and base
image were restored; ordinary candidate launch then took the changed-image
path, exited zero in 52.69 seconds and reported native, Radio and remote
lifecycle Ready at environment generation 19. This is a local development
image rollback, not release-package rollback qualification.

The workspace sentinel retained its exact 15 bytes and SHA-256
`d3f12501d1afb47c000025de95b3d7bd4797a5478df8dea75ee3d7d3f44fbaaf`.
The complete pre-rollback history remained as an unchanged 346,958-byte prefix
with SHA-256 `ec8de1ceefb0d33c69801d7d2594563b7813e85ccd62e964b096aa474eb1255d`.
Primary, Fresh and Controller containers retained their identities. Exact
local re-registration restored the unchanged Fresh route after the deliberate
mixed-version exclusion; the original unavailable-route set was restored.

Pre-review revision `829f2dc0646c27f42dae4dff3a330e8bde2f22b0` additionally
requires the recorded runtime-security intent and private-engine plan,
including its pinned image, to match current inputs before reuse. The same
complete Windows/Linux commands passed again: 995/1,091 tests, zero failures,
16 existing ignores per platform and strict Clippy on both. Its native release
executable has SHA-256
`2eff8178659a8d08c2ce49843ae458a15c03b0a0149363f52fa7849b790fdb08`.
On the restored older image pair, the first ordinary launch exited zero and
reported all readiness states, but advanced the route from 30 to 31 without
changing environment/process generations or any job. A subsequent repeat
exited zero in 30.72 seconds and preserved the complete operation record and
route; only the environment state's update timestamp changed. The first
post-rollback transition's cause is not established and that boundary remains
unqualified. The active-turn replay above used the current image pair and
revision `2bf8514`; these distinct observations are not interchangeable.

This passes the bounded active repeated-launch and overlapping CLI-exit cell.
Native Desktop/Remote, iPhone, simultaneous lifecycle-lock contention, remaining
deletion/recovery cases, physical platforms and final release qualification
remain open. Synthetic waits are not substantive daily-use or agent-hour
evidence. G8R, G10 and G9 are not accepted by these checks.

## Independent runtime observations after physical-Mac failure (2026-09-21)

Issue 113 exposed Controller environment/process 2/4 alongside a native
environment hint 1 and live process 5. A deterministic regression reproduced
the rejected import before correction. Reconciliation now accepts independently
stale observations after verifying the same owned resources and live process.
Controller observe/recovery discovers the actual process without restarting it;
native cache values and interrupted registration hints do not veto reuse.
Local stop quiesces the currently selected owned Hub route and then observes the
Controller instead of requiring those caches to match. Launch uses the resulting
Controller environment generation when publishing its SSH session and Hub route.

The change is confined to the existing core Controller registration check,
Docker lifecycle adapter and native runtime/radio/launch/stop paths. Existing
destructive-request identity, ownership, pending-operation and quiescence checks
remain. No service, store, dependency, durable format or public interface is added.

Validation:

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --all-features --locked -j 2 --quiet`: 1,001 passed,
  zero failures, 16 existing opt-in tests ignored.
- `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`:
  passed.
- Regression coverage includes crossed environment/process observations,
  counters above and below live values, durable observation after Controller
  reopen, healthy-process reuse, stale native registration hints, and foreign
  resource rejection. Existing retired-request and lifecycle tests still pass.

These automated results do not establish physical-Mac replay or a complete
Desktop/Slack acceptance result. Native packaging, installed-runtime replay and
the committed-source specification receipt are recorded with the correction PR.

### Hub publication and installed Windows replay (2026-09-21)

The final Hub route-publication path also rejected a verified current process 5
when its retained observation was 9. Its regression failed with
`environment route is stale` before correction. Registration now checks the
Hub's own route revision independently of the observed runtime counters.
Existing project identity, pending lifecycle and cleanup checks remain.
The regression covers corrected environment/process observations in either
direction, durable reopen, preserved conversation identities, another project's
unchanged routes, stale route revision rejection and idempotent re-registration.
No public interface, persistent format, process or dependency changes.

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --all-features --locked -j 2 --quiet`: 1,002 passed,
  zero failures, 16 existing opt-in tests ignored.
- `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`:
  passed.

The Windows package and Controller image built from merged main `142aab7` were
installed through their supported commands after verifying package hashes.
The ordinary PATH-resolved executable reports that revision and has SHA-256
`5f450d9ec5cdabf8ea268c276347b2c99c7e0a98f41c73bbae053ed638761fb4`.
First and repeated installed launch returned Ready against the retained running
environment. Its native environment observation refreshed from 1 to the
Controller's 2 while the live app-server stayed at 4. The repeated launch kept
the same resource record and Controller profile revision 5. Container identity,
start time and an already-running SSH proxy were unchanged. A new managed SSH
connection used the installed executable and successfully ran `codex --version`.
The Hub also remained running throughout this Controller/native replay.

That environment has Radio disabled. This is installed native launch and SSH
evidence, not a live Slack registration, Desktop agent-turn or physical-Mac
replay. The Hub follow-up's committed-source validation and image installation
are recorded with its PR; those broader manual claims remain unproven.

### Remove duplicate native Controller registration state (2026-09-21)

The native CLI retained a second Controller registration state machine although
its callers already queried the Controller's current inventory. A regression
reproduced a needless native record rewrite when only the Controller profile
revision changed. The correction removes that cache, its transitions and the
extra local acknowledgement after confirmed Controller retirement. Unchanged
runtime observations also leave native state untouched. Existing records remain
readable; writes retain the already-supported empty compatibility marker.

The three affected CLI files lose a net 158 production lines. No Hub, Controller,
public interface, persistent format, process, service or dependency is added or
changed. Exact resource ownership, current capability validation and interrupted
mutation recovery remain covered. Retained-record, profile-only observation,
Fresh, stop/removal and recovery tests pass; the cache-write regression failed
before the correction and passes afterward.

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --all-features --locked -j 2 --quiet`: 1,003 passed,
  zero failures, 16 existing opt-in tests ignored.
- `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`:
  passed.

Record committed-source specification validation and installed Windows replay
with the correction PR. These automated results do not establish physical-Mac
replay, live Slack acceptance or resolution of the separate network-interface
failure.


### Authoritative turn recovery after physical-Mac failure (2026-09-21)

The Radio reconnect path now delivers a retained turn's confirmed completion,
failure or interruption through the existing terminal-event and durable outbox
path. It retains a proven active turn across advancing runtime observations
under the same stable route and authorization, and retires superseded approval
controls. Recovery never interrupts or replays a turn. Unknown outcomes still
produce one explicit uncertainty result. A failed turn's actual error takes
precedence over earlier agent commentary.

The correction changes the existing Radio driver, controller and state modules;
Hub changes only adjust test call sites. Production changes total 120 added and
118 removed lines. No public interface, persistent field, dependency, process or
store changes. Regression cases cover terminal results at each authoritative
read, progress interleaved with recovery, crossed turn identity, active
continuation, current authorization, stale interactions and durable reopen
without another terminal presentation.

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --all-features --locked -j 2 --quiet`: 1,010 passed,
  zero failures, 16 existing opt-in tests ignored.
- `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`:
  passed.
- The canonical amendment at `3a1b50a` passed full trusted validation against
  `6b0715e` before implementation. Final committed-source validation is recorded
  with the correction PR.

These deterministic checks establish result delivery and active-state recovery.
Installed Hub/Slack and physical-Mac replay remain separate observations; this
change does not repair the separate network-interface or Workspace sandbox
failures.

### Native Default-mode questions, issue 180 (2026-10-08)

The owner approved the bounded option-description/custom-answer amendment before
implementation. Canonical preflight at `b505dce` passed full trusted validation
against `f696224172acb105d470e24874f9aacf273ffe32`. Runtime changes at `c33b3b1`
and `af2f75b` enable the existing native question path, retain exact choices and
descriptions, accept explicit custom answers, and render a visible deliberate
owner mention with actionable question and approval blocks. Unsupported or
malformed requests interrupt without inventing an empty answer.

The managed Codex default enables `features.default_mode_request_user_input`;
explicit feature and approval settings remain authoritative. Ordinary driver
initialization checks the actual upstream feature advertisement. Current saved
envelopes retain their versions and digests when optional `choiceDetails` is
absent; new details carry their own checked version. The shared Codex schema
identifier remains stable for unchanged session/auxiliary consumers. Native
pending displays use the existing bounded in-memory budget. Thread buttons hold
only their existing opaque correlation and resolve display through current
controller and driver authority; existing embedded controls remain readable.
No production dependency, service, store, or historical converter was added.

Local validation used Rust 1.94.1 with `CARGO_BUILD_JOBS=2`,
`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and
`CARGO_INCREMENTAL=0`:

- `cargo test --workspace --all-targets --all-features --locked --quiet`:
  final code passed on Windows (1,121 passed, 21 existing opt-in ignores) and
  Linux (1,248 passed, 22 existing opt-in ignores).
- `cargo test -p spacesuit-radio --lib --all-features --locked --quiet`:
  final correction passed, Windows 398 passed/1 ignored and Linux
  520 passed/1 ignored. Existing opt-in ignores remain unclaimed.
- `cargo clippy --workspace --all-targets --all-features --locked --quiet -- -D warnings`:
  passed on Windows and Linux after the correction.
- `cargo fmt --all -- --check`: passed.
- Linux checks used the official `rust:1.94.1-bookworm` image, a read-only source
  mount, disposable Cargo caches, and a temporary writable mount for existing
  core projection tests. No GitHub Actions run was dispatched.

Native qualification used Codex 0.160.0 and its existing official app-server
proxy. `thread/start`, `turn/start`, the actual `item/tool/requestUserInput`
request, an explicit response, `serverRequest/resolved`, and useful completed
output passed for a new Default-mode YOLO task and a resumed task with a custom
answer. A saved `on-request`/read-only task passed after `thread/unsubscribe`
and `thread/resume`; both restrictions remained intact. Upstream intentionally
ignores config overrides for already loaded threads, so feature adoption uses
managed configuration and ordinary reload. An actual
`item/commandExecution/requestApproval` with no additional permissions accepted
the exact response, completed its synthetic command, and reported its result.
These native checks do not substitute for the Slack journeys below.

The local candidate was built with
`cargo build -p spacesuit-radio --bin spacesuit-radio-hub --all-features --locked --quiet`
and installed through `spacesuit radio ensure --image spacesuit-radio-hub:issue180-af2f75b`.
Hub executable SHA-256:
`0a429b9d11fd29ff1def4c0e8a55fb1036fe6bf27b9ccb8b1631e433e639d8da`.
The existing environment was launched through the candidate CLI using the
normal project launch path. Other project environments were not changed.

An initial real question was published under `needs-attention-and-completion`,
an authenticated Slack answer was recorded once, and the same task completed a
report containing that answer and the expected arithmetic. The owner confirmed
answering Cobalt on a physical phone after receiving a Slack push notification.
Publication, explicit answer/continuation, and that observed phone push passed.
The initial displayed question blocks omitted the visible mention although its
fallback text carried it; `af2f75b` adds the visible mention. A later opening of
the consumed control correctly showed an unavailable request. Browser/OS push
delivery is not claimed. Personal notification settings were not changed.

Final-candidate live observations used the same retained native task:

| Journey | Observed result |
| --- | --- |
| `needs-attention` question | Actual question, Answer control and visible owner mention; explicit Amber answer produced the requested report and arithmetic. |
| `needs-attention-and-completion` question | Thread modal displayed actual options and descriptions; cancel left the request pending. App Home displayed the same pending question and reopened its modal. Empty submission showed field feedback without resolving the request. Explicit custom answer Moonstone produced the requested two-line report, with visible question and completion mentions. The request remained pending for almost two minutes before submission. |
| `off` question | Actual question and Answer control remained visible without an owner mention. Explicit selection of Brief through the thread modal produced the correct report, also without a deliberate mention. |
| Eligible native command approval | Only the synthetic task was temporarily set to `on-request` and `:read-only` using `thread/settings/update`. A real request for `printf radio-approval-check` displayed its reason, Approve/Deny and the owner mention. Explicit Web approval produced the exact output in the same task. |
| Exact consumption | Controller state recorded four successful question responses and one successful approval response, with no pending interactions after completion. Unit/contract tests additionally cover invalid authority, expired/stale/replayed responses, exact response shape and first-response wins. |

Policy changes used `spacesuit radio set-project-notifications --project-id
spacesuit --policy <policy>` for each of `needs-attention`, `off`, and
`needs-attention-and-completion`. The original combined policy and the synthetic
task's original `never`/`:danger-full-access` settings were restored and read
back. Hub replacement was followed by the ordinary project launch to restore
the environment registration; retained task identity and useful continuation
were verified afterward. The review fixture remains available to the owner.

Final trusted validation uses the repository's independently materialized
bootstrap with `GITHUB_BASE_REF=main`, the base commit above, the reviewed HEAD,
and enforcement root
`sha256:0a88db4ea3999118e9b91c39a9fa4c047307d1fac0360725a6e23d2ddb81a80a`.
The exact final receipt and reviewed commit are recorded with the pull request.
This bounded issue-180 evidence does not accept aggregate G8R/G10 or claim
desktop OS/browser push delivery, other notification settings, or other devices.
