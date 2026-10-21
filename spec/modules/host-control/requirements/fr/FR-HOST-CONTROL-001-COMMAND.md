---
id: FR-HOST-CONTROL-001-COMMAND
aliases: []
type: fr
title: Process native operational requests
status: draft
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-19'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PRIV-001]
---

# FR-HOST-CONTROL-001-COMMAND: Process native operational requests

## Requirement statement

The system SHALL process every supported native operation as a closed discriminated request and return the same operation-specific typed outcome through human, JSON, or JSONL rendering with safe noninteractive behavior and deterministic no-color semantics.

Human-readable output is the native CLI default, including project commands,
Radio status, Codex update/headless results and exec. Machine envelopes require
explicit `--format json` or `--format jsonl`; raw stdout/stderr from an executed
program remain that program's content. Configuration-schema JSON export also
requires `--format json`.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Machine command
```gherkin
Given a noninteractive caller selects JSON or JSONL
When an operation completes
Then stdout contains only a versioned discriminated payload diagnostics use stderr and the operation-specific result or typed error determines a stable exit category
```

### AC-2: Destructive prompt unavailable
```gherkin
Given a destructive operation lacks its required noninteractive authorization or --yes removal confirmation
When the command runs without a TTY
Then OPS_DESTRUCTIVE_REFUSED is returned and zero mutation occurs
```

### AC-3: Human no-color behavior
```gherkin
Given human output is selected and --no-color is present or NO_COLOR exists even with an empty value or a destination stream is not a TTY
When the command renders stdout and diagnostics
Then the affected stream contains no ANSI styling sequence and its semantic content is identical to the colored human rendering
And only an interactive checkbox selector may use terminal cursor controls on its TTY stderr stream
```

### AC-4: Default interactive front door
```gherkin
Given the current directory belongs to an initialized Spacesuit project
When the developer invokes spacesuit with no subcommand
Then the invocation normalizes to the exact spacesuit launch request and launches or reuses the environment without attaching a native client
And it has no divergent defaults authority lifecycle path or fallback
```

### AC-5: Usable project initialization
```gherkin
Given the current project has no Spacesuit configuration
When the developer invokes spacesuit init
Then Spacesuit normalizes a dedicated init request with template spacesuit-default/11 and previews and atomically creates .devcontainer/spacesuit.yaml, .devcontainer/spacesuit.compose.yaml, .devcontainer/Dockerfile, .devcontainer/.dockerignore, .devcontainer/devcontainer.json, and .devcontainer/.gitignore from the frozen template
And it works from source or a package, preserves unrelated existing .devcontainer content, and does not resolve a plan create an environment access credentials or overwrite any destination
```

### AC-6: Launch with optional project path and native connection
```gherkin
Given the current directory belongs to an initialized Spacesuit project or the developer supplies --project with its filesystem path
When the developer invokes spacesuit launch
Then Spacesuit selects creates or reuses the exact managed environment and starts or reuses its image-owned Codex app-server without attaching a native client
And the typed result identifies the same Compose service, container, workspace, thread, and attach target later used by spacesuit launch --connect and VS Code Dev Containers
When the developer invokes spacesuit launch --connect or spacesuit launch -c
Then Spacesuit performs that same launch and additionally attaches the installed compatible native Codex client
And equal current project inputs reuse prepared inputs without repeating full preparation while current runtime checks still precede attachment
```

### AC-7: Named and default sessions
```gherkin
Given one initialized project
When the developer omits --session on an environment operation other than removal
Then Spacesuit selects the environment whose literal session name is default
When the developer supplies --session review
Then Spacesuit selects the independent named environment and its display container name includes the project and review names
And the display name is spacesuit-project-session, adding a random six-character lowercase hexadecimal suffix only when the simple name belongs to a different environment
And the primary Docker hostname is project-session including literal default, independently of the resource-name prefix or collision suffix
And an owned hostname mismatch follows the existing immutable-setting replacement while preserving workspace and Codex state
And immutable environment identity and ownership proof rather than the display name authorize every operation
```

### AC-8: Choose environments for removal
```gherkin
Given the current initialized project or an explicitly named registered project
When the developer runs remove without --session in an interactive terminal
Then Spacesuit lists only that project's current environments including unfinished launches
And the developer chooses one or more entries using checkboxes without typing entry numbers
And arrow keys move focus Space toggles a checkbox Enter submits checked entries and Escape cancels
And all checkboxes start unchecked and submitting no checked entries cancels
And Spacesuit previews every selected environment before one removal confirmation
And only those exact selections may be removed through their existing lifecycle owner
When no environment exists
Then Spacesuit reports that fact without mutation or a backend-failure claim
When no interactive terminal is available or --session names a missing environment
Then Spacesuit reports the selected project and actionable selection guidance without mutation
```

An explicit `remove --session NAME` selects one environment directly, including
`--session default`. `--yes` skips removal confirmation, never environment
selection. `--dry-run` shows the selected previews without deleting anything.
An explicit session bypasses the checkbox interface, and `--yes` also bypasses
the remaining confirmation. Machine output keeps prompts on TTY stderr and emits
one final result on stdout. Refusal and cancellation perform no deletion. The
chooser preserves the existing component selection and never selects shared services.

### AC-9: Separate running access from startup
```gherkin
Given the selected environment is already running with equal current prepared inputs
When Spacesuit executes a command or reconnects a client
Then it uses the exact current boot without repeating startup capability discovery image preparation or input publication
And current ownership process transport and authority checks govern that operation
When the developer requests status
Then Spacesuit observes current state without preparing inputs or starting the environment
```

## Data requirements

- Inputs: Native argv as an argument array, TTY and stdin state for each output stream, selected output encoding, resolved color mode (`auto` or `never`), one closed operation-specific object, one closed global/project/environment scope, and any required destructive authorization ID or removal confirmation.
- Outputs: One discriminated operation request, one operation-specific typed result or typed error, stable exit category, human rendering or versioned JSON/JSONL envelope, and diagnostics or progress on stderr.
- Validation rules: Normalize a no-subcommand invocation to the same closed `launch` request used by explicit `spacesuit launch`; there is no second lifecycle owner. `launch` starts or reuses the image-owned app-server and stops before native-client attach unless its closed `connect` option is true. Startup, status, execution and reconnect use their distinct operation checks; access to an already running environment does not itself repeat startup. The project-selecting `launch`, `codex`, and `exec` commands discover the nearest initialized ancestor when `--project` is omitted and select the exact filesystem project root named when that option is present; `init --project` uses the same path meaning for its target root. The optional `--session` selector maps to one stable independent environment; omission is exactly `--session default` except for the interactive removal selection in AC-8. `init` is a distinct project-scoped, plan-free operation with template exactly `spacesuit-default/11`. It renders `init-template.yaml`, atomically creates exactly `.devcontainer/spacesuit.yaml`, `.devcontainer/spacesuit.compose.yaml`, `.devcontainer/Dockerfile`, `.devcontainer/.dockerignore`, `.devcontainer/devcontainer.json`, and `.devcontainer/.gitignore`, preserves unrelated existing `.devcontainer` entries, refuses any destination conflict, and performs no environment, credential, or Codex-session access. The descriptor names the committed Compose service, invokes native `spacesuit launch --project` with the exact local project root, and selects the resulting exact managed environment. Rendering and command options never add authority beyond the resolved project configuration.

## Error handling

Ordinary native launch in default-allow mode SHALL permit the explicit
workspace-ready result in IFC-HOST-CONTROL-OPERATIONS-001 while the Controller
finishes client services. `--wait-ready`, `--connect` and `--pair` SHALL await full
readiness. Strong mode SHALL always await full readiness. Early completion SHALL
not report pending client services as ready or bypass attachment authentication.

- `OPS_INVALID_REQUEST` and `OPS_DESTRUCTIVE_REFUSED` are non-retryable until
  the caller changes the request or supplies the required exact authorization
  or removal confirmation.
- `OPS_INIT_SOURCE_INVALID` and `OPS_INIT_TEMPLATE_MISMATCH` fail before file
  creation and are non-retryable until the named source or implementation is
  corrected.
- Command parsing never retries or mutates. Runtime retry policy belongs to the accepted typed operation after journaling.

## Edge cases to test

1. redirected or closed stdin with and without a TTY.
2. unknown Codex arguments containing spaces, Unicode, repeated values, or leading dashes.
3. broken-pipe JSONL consumer and stderr progress under backpressure.
4. destructive authorization for one scope replayed against another operation.
5. plan fingerprint on a plan-free operation or omitted from a plan-consuming operation.
6. `NO_COLOR` absent, empty, and non-empty; `--no-color` with a TTY; independently redirected stdout and stderr; and JSON/JSONL requested from a TTY.
7. bare `spacesuit` and explicit `spacesuit launch` from the same initialized
   project produce the same normalized request, plan fingerprint, environment
   identity, official app-server launch, and outcome; `launch -c` changes only
   native-client attachment.
8. `spacesuit init` against an empty project, an existing valid configuration,
   each conflicting destination or ancestor, a partial prior write, and
   symlink or reparse-point targets.
9. remote initialization with explicit ref, symbolic branch, and detached
   commit; local-only initialization; missing, invalid, credential-bearing, or
   ambiguous origin; source versus packaged execution; Docker Desktop,
   OrbStack, explicit context, changed input after preview; unresolved token;
   CRLF/BOM drift; and any attempted
   fifth output file. Inject failure before and after creation of each of the
   four required outputs and prove all-or-nothing publication.
10. `spacesuit launch`, `spacesuit launch -c`, and Dev Containers entry resolve
    the same project, plan, environment identity, container, runtime user,
    workspace, app-server, and thread; only `launch -c` attaches a native client.
11. omitted `--session`, explicit `--session default`, two valid named sessions, invalid names, and selection
    of each named session through launch, stop, status, exec, and removal;
    verify the exact primary container name `spacesuit-<project>-<session>`,
    including the literal `default` session. Use the configured project name;
    do not truncate it. Reuse requires the current immutable ownership checks.
    A proven foreign collision permits a random six-character hexadecimal suffix;
    uncertain ownership fails. Retry reuses any already created owned container.
    Names outside provider limits and exhausted bounded allocation fail visibly.
    Verify exact `project-session` Docker hostnames for default and named sessions,
    without a collision suffix. An owned hostname mismatch requires the existing
    state-preserving replacement; subsequent matching launches reuse compute.

## Observability evidence

- Golden argv-to-request fixtures for every operation kind and family,
  byte-exact remote/local initialization renders and manifest digests,
  request-to-result-family fixtures, typed error-detail and enforcement-proof
  fixtures, machine-schema and stdout/stderr snapshots, exit-category matrix,
  byte-for-byte ANSI scans for every color/TTY/output-mode combination,
  shell-injection sentinels, and noninteractive zero-mutation proof.

## Open questions

- None.
