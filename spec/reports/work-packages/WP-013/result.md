# WP-013 result and G8 contribution

Result: implementation complete; G8 contribution recorded; no owner verdict inferred

WP-013 is squash-merged as `13fdc14` through
[PR 22](https://github.com/spacesuitdev/spacesuit/pull/22).

The focused native Windows 10 x64 (10.0.19045) Docker Desktop test ran two independently
owned environments with separate containers, workspace volumes, networks,
rootless private-engine containers and volumes, ownership receipts, journals,
and controller operations. Each retained its own sentinel. Removing the first
left the second running and unchanged; removing the second left zero owned
containers, networks, or volumes.

The first run exposed exhaustion of Docker's predefined address pools on a
host with many unrelated networks. The bounded correction assigns each owned
network a deterministic `/28` within the product's network range and retries
at most 64 collision candidates. It adds no allocator service, persistent
store, worker pool, lease, scheduler, runner, or corpus.

## Evidence

- Live Windows/Docker Desktop isolation test: passed in 102.43 seconds.
- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  passed.
- `cargo test --workspace --all-features`: passed, 217 ordinary tests; eight
  explicitly selected live Docker tests remained ignored by that command.
- GitHub Actions run
  [32670916954]([historical workflow run]):
  native macOS Apple Silicon passed in 2m01s and Intel passed in 5m06s.
- Final native Windows inventory: zero Spacesuit-owned containers, networks,
  and volumes.

The hosted Mac checks establish portable Rust compilation and ordinary-test
conformance only. They do not replace WP-014's required native Docker Desktop
or OrbStack cells.

## Deferred-surface correction

The 2026-08-24 completion audit removed the previously reserved worker-pool
configuration, operation kind, lock scope, host-control records, examples, and
public command claims. Schema 1 now rejects `concurrency.pools`, and current
release qualification covers only independently owned environments. This
follow-up adds no runtime subsystem and does not change the already-passing
two-environment Docker behavior.

The correction is squash-merged as `3b827e5` through
[PR 26](https://github.com/spacesuitdev/spacesuit/pull/26). Local Windows format,
strict Clippy, and all-feature workspace tests passed (301 tests; nine explicit
live-provider tests ignored). GitHub Actions run
[32726114003]([historical workflow run])
passed on Apple Silicon in 2m56s and Intel in 5m23s.

## 2026-08-25 qualification replay correction

WP-017 replay found that the focused test asserted zero owned volumes while
both explicit cleanup authorizations omitted the durable Codex-session volume.
The two cleanup requests now authorize that already-declared scope; production
cleanup behavior and authority are unchanged. The exact native-Windows
two-environment replay passed in 110.81 seconds: environment A was removed
completely, environment B remained healthy with its unchanged sentinel and
receipt-bound resources, and final cleanup left zero resources owned by either
test identity.

Formatting, full workspace Clippy with warnings denied, 362 ordinary workspace
tests, and focused specification tooling schema, trace, coverage, and interface checks
passed. The two-line correction was squash-merged as
`f289784e20e69123157eac68706da02d734e1783` through
[PR 56](https://github.com/spacesuitdev/spacesuit/pull/56).

## 2026-08-29 scope-aligned replay

The focused test now exercises exactly the current WP-013 requirement: two
ordinary Spacesuit environments on the same Windows Docker Desktop backend.
It no longer starts strong-network policy services or private Docker engines
to prove ordinary environment independence. The replay passed in 77.89
seconds. Both containers, workspace volumes, Codex-session volumes, ownership
records, and sentinels were distinct; removing the first left the second
running and unchanged; final cleanup left no resources owned by either test
identity.
