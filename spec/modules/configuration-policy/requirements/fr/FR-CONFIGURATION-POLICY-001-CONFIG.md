---
id: FR-CONFIGURATION-POLICY-001-CONFIG
aliases: []
type: fr
title: Validate project configuration
status: draft
module: configuration-policy
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-12-14'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-003]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-002, NFR-PLATFORM-SEC-001]
---

# FR-CONFIGURATION-POLICY-001-CONFIG: Validate project configuration

## Requirement statement

The system SHALL discover and strictly validate one user-authored
`.devcontainer/spacesuit.yaml` for the current project. Schema 1 is a closed,
documented project-settings contract; derived identifiers, runtime plans,
provider records, tool inventories, hook graphs, verification state, lifecycle
journals, and evidence data are internal and SHALL NOT be user settings.

The public contract SHALL cover every project choice required to realize a
usable project: project identity, named runtime, repository and ref, an optional prebuilt
image selection, optional runtime resources, upstream Codex configuration,
optional Spacesuit-owned commit attribution, update policy, Spacesuit context
injection, skills,
Git/SSH/GitHub/Codex authentication, environment values, seed files,
read-only/read-write mounts, Git identity, kubeconfig projection, network mode
and routes, container host/private-engine access, container GPU access, and
Radio. Native host backend product, context, installation defaults, provider
records, and image-build mechanics are host or distribution state and SHALL
NOT be project settings. A setting is unsupported until its declared runtime
effect is implemented and tested; accepting then silently dropping it is an error.
Default-mode Kubernetes engine settings are the explicit exception: requested
values remain visible, effective access is denied, and status explains that they
have no effect. Strong mode rejects each incompatible request with its exact reason.

The Codex version SHALL NOT be authored in project configuration or supplied as
an invocation override. The selected image supplies the verified baseline
official app-server release. `agents.codex.auto_update` controls periodic
Controller preparation and safe activation under FR-HOST-CONTROL-011-CODEX-UPDATES;
it cannot select an arbitrary version. `connect` uses the installed
official native client and evaluates actual handshake and required-operation
compatibility; a version difference alone is not a configuration error.

Typed invocation overrides SHALL use the same validation and redaction rules as
the project file. Common settings including repository and ref have direct
flags; a validated invocation overlay may override any public setting. Override
precedence is direct flag, invocation overlay, project file, then safe default.
Overrides SHALL NOT persist unless the project file is explicitly edited.

## Acceptance criteria

### AC-1: Compact closed project document

```gherkin
Given a schema 1 project file contains only documented public settings
When Spacesuit loads it
Then the file is duplicate-key rejecting and closed at every object
And one deterministic redacted internal plan is produced without requiring internal plan fields
```

### AC-2: Complete project settings have consumers

```gherkin
Given a project selects repository image projection authentication context skill network engine GPU Codex update or Radio settings
When the project is launched
Then each selected setting is consumed by one owning runtime component
And no accepted setting is silently discarded or replaced by a different environment source
```

### AC-3: Secrets remain private

```gherkin
Given a token setting contains a correctly typed literal env://NAME ${NAME} or op:// reference
When configuration is validated canonicalized planned logged or diagnosed
Then the secret value and reference are absent from every public or retained output
And the trusted host resolves it only at the declared credential boundary
```

Literal tokens remain supported for simple setup; generated examples recommend
environment or 1Password references. Interpolation occupies the whole value.

### AC-4: Image supplies the Codex baseline

```gherkin
Given a valid project configuration selects or omits a project image
When Spacesuit resolves the environment Codex release
Then the baseline release is derived from verified image metadata
And an enabled auto-update policy can only advance to a verified official standalone release
And neither configuration nor an invocation can select an arbitrary Codex version
```

### AC-5: Overrides are typed and bounded

```gherkin
Given a valid project file and invocation overrides
When configuration is resolved
Then direct flags override the invocation overlay which overrides the project file
And the merged public document is validated and redacted before any host or provider access
And the stored project file is unchanged
```

### AC-6: Workspace and image choices are compact

```gherkin
Given remote workspace omits its repository or local-only supplies one or container declares build user or an invalid image
When configuration is validated
Then CFG_SCHEMA_INVALID is returned before source or provider access
```

### AC-7: Network defaults remain usable

```gherkin
Given network mode is omitted or default-allow
When configuration is resolved
Then ordinary internet model endpoint and Radio connectivity remain available
And Docker preserves separately granted host-engine connectivity
And Kubernetes reports engine settings as ineffective with access denied
And only explicit default-deny selects strong network enforcement
```

### AC-8: Named runtime selection has no cluster mechanics

```gherkin
Given configuration selects a runtime name or omits it
When the project is registered
Then the name resolves through a machine-local runtime binding and omission selects docker
And registration saves the selected runtime for later commands without per-command runtime flags
And raw cluster workload RBAC policy scheduling and PVC fields are rejected as unknown settings
And kubeconfig seed context and loopback rewrite remain optional workload inputs
```

### AC-9: Context and status settings have honest scopes

```gherkin
Given spacesuit_context lists zero or more project-relative files and agents.codex.statusline is configured
When the project document is compiled
Then the context sources retain their declared order for later collision-safe injection
And the status-line selection is retained for a Spacesuit-launched native CLI and optional Slack inheritance
And no plan claims that Desktop or Remote will render that status line
```

### AC-10: Commit attribution is Spacesuit-owned and optional

```gherkin
Given agents.codex.commit_attribution is absent or contains one nonblank control-free Git identity
When the project document is compiled
Then absence adds no attribution behavior and a configured identity is retained only as codex.commitAttribution for managed-requirements materialization
And the value never enters upstream config.toml or the removed codex_git_commit feature
```

### AC-12: Codex permission defaults are configurable

```gherkin
Given agents.codex.configuration omits approval_policy sandbox_mode or features.default_mode_request_user_input
When the project document is compiled
Then each omitted key defaults independently to never danger-full-access or true respectively
And explicit upstream values and unrelated configuration keys are preserved
And the same defaults apply when agents or codex or configuration is omitted
```

These are Codex defaults inside the environment; the outer environment remains
the authority boundary. Project authors can override either value through the
existing upstream-shaped configuration object.

### AC-13: Project GitHub access

```gherkin
Given a project has no explicit GitHub connector selection
When Spacesuit compiles it for a new or existing environment
Then Codex's GitHub connector is enabled by default for supported GitHub operations
And the connector requires no GitHub CLI token in the environment
And agents.codex.github_connector explicitly enables or disables that connector
And an explicit per-app enabled boolean is preserved when the typed setting is absent
And other app controls, Git transport, gh authentication and network authority remain unchanged
```

## Validation rules

### AC-11: Scope-explicit project storage

```gherkin
Given storage is omitted or independently selects container or volume for workspace and codex_home
When project configuration is resolved
Then each omitted scope defaults to container and both selections are carried to provider realization
And each name has the exact directory scope stated in ADR-024
And an unknown field or storage value is rejected before provider mutation
```

- Reject invalid UTF-8, byte-order marks, duplicate mappings, unknown fields,
  invalid enums and paths, embedded URL credentials, and ambiguous choices
  before I/O.
- Remote repositories accept HTTPS, `ssh://`, or scp-style SSH and an optional
  exact `branch:`, `tag:`, `commit:`, `remote-ref:`, or `pull-request:` value.
- `container` is optional. It may select one prebuilt image and optional
  resources plus engine/GPU settings; omission selects the installation's
  documented default image channel. `build`, `user`, and physical backend fields are
  invalid project settings. Project Dockerfiles are built only by an explicit
  image-build operation outside ordinary launch.
- `agents.codex.configuration` retains upstream `config.toml` key shape;
  Spacesuit SHALL NOT maintain a divergent allowlist. The removed upstream
  `commit_attribution` field is the one exception: it is rejected with
  `CFG_SCHEMA_INVALID` because current Codex does not implement custom values.
- `agents.codex.commit_attribution` accepts only a nonblank, control-free
  identity such as `Example Name <commits@example.com>`. It is a separate
  Spacesuit-owned setting; omission leaves native backend attribution
  untouched.
- `agents.codex.auto_update` defaults true when omitted; explicit false survives.
  `update_interval_hours` is integer 1 through 168, default 24. `update_activation`
  is `between-turns` (default) or `on-start`. `update_idle_seconds` is an integer
  from 1 through 86400, default 60, governing the observed idle interval before a
  best-effort live swap. The optional image builder is enabled
  independently at installation level. Project policy supplies no version or
  builder image. `statusline` applies
  only to native CLI launches owned by Spacesuit and to Slack's derived status
  presentation.
- `spacesuit_context.injection.files` is an optional ordered list of unique
  project-relative regular files. It has no target or precedence fields; later
  projection assigns a collision-safe randomized target per source.
- Default network mode is `default-allow`; `default-deny` retains the configured
  model and Radio routes in addition to explicit routes.
- Host-engine and GPU access are independent settings nested beneath
  `container`. Ordinary operation defaults to raw host-engine and allowed GPU
  access on Docker; strong operation requires explicit grants and never silently
  widens them. Kubernetes resolves engine access denied and reports default-mode
  requests as ineffective; incompatible strong-mode requests fail before effects.
- `runtime` selects a registered name, defaulting to `docker`. Machine-local
  connection details are private. Later operations use the saved registration;
  invocation overrides cannot redirect it to another runtime.
- Every host path is containment checked at use time and every secret is
  redacted before canonicalization.

## Error handling

- `CFG_SCHEMA_INVALID`: syntax, schema version, unknown field, type, enum, path,
  discriminator, or merged-override failure.
- `CFG_CAPABILITY_CONFLICT`: contradictory public choices or a selected setting
  with no owning runtime consumer.
- Errors are non-retryable until configuration or overrides change and occur
  before mutation or credential delivery.

## Evidence

Ordinary Rust tests cover public-schema positive/negative fixtures, override
precedence, secret rotation/redaction, public-to-internal expansion, and a
descriptor-consumer sentinel. No separate evidence runner or bulk corpus is
required.
