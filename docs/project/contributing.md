# Contributing

Spacesuit changes often cross configuration, runtime behavior, security claims,
state, machine output, tests, and documentation. Keep each contribution one
coherent product change with evidence that those surfaces still agree.

## Build and test

Start with a Git checkout, a native linker and [rustup](https://rustup.rs/).
On macOS, install the Xcode Command Line Tools. On Windows, use the MSVC
Rust toolchain and Visual Studio Build Tools with the C++ workload and
Windows SDK. Keep the full output of `git rev-parse HEAD` in build records.
The first Cargo command uses `rust-toolchain.toml` to select Rust 1.100.1.

Open the checkout as a normal folder. The optional `.devcontainer` setup
uses an installed Spacesuit CLI and the local base image described below. Skip the editor's **Reopen in Container** prompt for this build.

From the repository root, fetch the locked dependencies once. The remaining
Cargo commands can use the local cache.

```sh
cargo fetch --locked
cargo build --locked --offline --package spacesuit-cli --bin spacesuit
cargo run --locked --offline --package spacesuit-cli --bin spacesuit -- --version
cargo run --locked --offline --package spacesuit-cli --bin spacesuit -- config validate docs/examples/spacesuit.minimal.yaml
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --all-features
```

On macOS, if a local socket test reports a path longer than `SUN_LEN`,
set `TMPDIR` to a short, private temporary directory for that run. To
rerun the suite serially, append `-- --test-threads=1` to the test command.

Cargo places the debug CLI in `target/debug` by default. The smoke checks
above run that build directly. They leave any installed CLI and running
environments alone. Some integration tests are ignored by default because
they require dedicated hosts, cluster resources, credentials or disposable
environments. Review each test's prerequisites before opting in.

For the handbook checks, use Python 3.11 or later in a disposable virtual
environment. The Rust CLI builds independently of these documentation
and packaging tools.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install PyYAML==6.0.3 jsonschema==4.26.0
python -B tests/test_public_content.py
python -B -m unittest discover -s release -p 'test_*.py'
python -B packaging/collaboration/test_build_bundle.py
```

On Windows activate with `.venv\Scripts\Activate.ps1` in PowerShell.
After reviewing changed pages and assets, update `contentRevision` in
[`public-content-manifest.yaml`](../../spec/system/interfaces/platform/public-content-manifest.yaml)
using the digest reported by the content test. Run it again to verify.

## Local runtime images

Start in a clean clone with Docker Buildx, Linux containers and a disposable
Docker context. Check `docker context show` before proceeding. The build
downloads upstream dependencies. Use source you trust and keep private
files out of the build context. Each command loads one native Linux image
into the selected engine. Nothing is pushed.

```sh
revision=$(git rev-parse HEAD)
docker buildx build --load --label "org.opencontainers.image.revision=$revision" -f images/base/Dockerfile -t spacesuit-base:local .
docker buildx build --load --label "org.opencontainers.image.revision=$revision" -f images/radio-hub/Dockerfile -t spacesuit-radio-hub:local .
docker buildx build --load --label "org.opencontainers.image.revision=$revision" -f images/runtime-controller/Dockerfile -t spacesuit-runtime-controller:local .
docker buildx build --load --label "org.opencontainers.image.revision=$revision" -f images/runtime-controller/Dockerfile --target network-engine -t spacesuit-network-engine:local .
```

The development container requires its pinned image. To work locally
without that image, use a disposable project and change the fallback image in its generated
`.devcontainer/spacesuit.compose.yaml` to that tag. If using a custom
Dockerfile, change its `FROM` line too. Set `SPACESUIT_RADIO_HUB_IMAGE` and
`SPACESUIT_RUNTIME_CONTROLLER_IMAGE` to the corresponding local tags when
exercising those Docker services. A Kubernetes cluster needs its own image
access. Local Docker tags alone do not make images available to a cluster.

For ignored integration tests, read the prerequisites at the test definition.
Inputs are grouped by feature, for example `SPACESUIT_WORKSPACE_DOCKER_CONTEXT`
and `SPACESUIT_WORKSPACE_DOCKER_IMAGE`. Use dedicated disposable resources.

## Before changing implementation

Describe the user-visible behavior, supported platforms, affected capability
paths, state scopes, external interfaces, failure behavior and tests. Check the [specifications](../../spec/README.md)
and resolve conflicts before implementing a different behavior.

Do not work directly on `main`. Preserve unrelated user changes and use one
logical product change per branch and review.

## Configuration and interfaces

`.devcontainer/spacesuit.yaml`, resolved plans, component bindings, machine envelopes,
operation requests and results, journal records, receipts, and compatibility
manifests are strict versioned interfaces. New fields need validation,
semantics, redaction, compatibility, plan-diff, negative, and unknown-field
tests.

Do not add a provider-native escape fragment or free-form map where a typed
product decision belongs. Command-line options may select or render authority;
they cannot grant it.

## Security changes

State the trusted control, every workload origin it covers, admission order,
inspection method, negative probes, enforcement-health behavior, and residual
risk. No denied behavior is documented as enforced until the negative test
passes on every claimed real platform combination.

Do not fix an unsupported request by silently widening a route, changing a
mount mechanism, substituting an engine, importing ambient credentials, or
falling back to host execution.

## State and cleanup

Every created resource needs stable ownership, an immutable provider receipt,
a lifecycle scope, recovery behavior, and exact cleanup proof. Destructive
tests use isolated fixtures and verify the resolved absolute targets before
mutation. Ambiguous resources remain untouched.

Changes to hooks or external actions must declare idempotency, bounded retry,
or compensation. A timeout alone is not evidence that retry is safe.

## Pull request evidence

A contribution describes:

- user-visible behavior and interfaces changed;
- examples and regression tests for the behavior covered;
- security, privacy, state, and cleanup effects;
- exact build, lint, unit, contract, integration, and security commands;
- platform-specific results on every affected real combination;
- failure-injection, negative, concurrency, and recovery results;
- migration, update, rollback, and compatibility effects;
- documentation and visual changes; and
- known limitations or rejected combinations.

Keep generated evidence bounded and free of secrets, prompts, model output,
private source, and host-private paths.

## Documentation

Treat the README and handbook as product interfaces. Update behavior, commands,
configuration, limitations, platform claims, links, examples, and evidence in
the same contribution. New visual assets must be independently created from the
Spacesuit brief, accessible, dependency-free, and recorded in provenance.

See [release evidence](release-evidence.md), [security model](../security/model.md),
and [configuration](../reference/configuration.md).
