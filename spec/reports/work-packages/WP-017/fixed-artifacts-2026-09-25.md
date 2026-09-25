# Fixed local artifacts and Windows installation — 2026-09-25

WP-017 checkpoints I/J, consuming WP-014/015 packaging and WP-016 SSH
preparation. The fixed native source is merged
`935a78753ba3439d23568f4fa6305d6b3ddf3b75` from
[PR 149](https://github.com/littleware/spacesuit/pull/149). Its tree equals the
tested PR tree. The existing [WP-016 result](../WP-016/ssh-preparation-2026-09-25.md)
records the Windows Rust checks and SSH behavior. This report adds artifact
checks and installation evidence; it does not change product code or accept G9.

## Exact artifacts

The unsigned Windows package is `spacesuit-0.1.0-windows-x86_64.zip`, built
from that clean merged source. Its SHA-256 is
`7fc01ce8c18667225c33037536295e016eb0a3f104e0b425b0cfe0c8ceaa8c37`.
The packaged CLI reports product version `0.1.0`, the exact source above,
build ID `release-0.1.0-935a78753ba3`, and Windows AMD64. All six manifest
file hashes pass in both the expanded package and ZIP entries; the archive
checksum and manifest agree. Setup starts successfully. The reviewed native
notice files are included and unchanged from H's qualified inputs.

The rollback package has source
`d0fdfa189a095377cb5bab961dfb84128d723860` and ZIP SHA-256
`42f20e8f6bdd25d3ad87bc5408a55641e648c6fed61ce84f189306004999014f`.
Its complete manifest file hashes were also verified before use.

The selected local Linux AMD64 image IDs are unchanged from the
[H notice and source audit](os-notices-2026-09-25.md):

| Image | Exact local ID |
|---|---|
| Development | `sha256:37188272a80d4063690d1aeede2969d6a61f95a55c2c8fcbb6dc41d9c7e73946` |
| Radio Hub | `sha256:25264fc34fd1113d0a71e6ee4cc8072f7bfad7c01f54ce032335c899eba9967c` |
| Runtime Controller | `sha256:0fe74c224d063907351a1122f7aa55a2316b008efb128971bf75cf52c86b55d3` |

Docker inspection reconfirms all three IDs and architectures. The source
delta from the rollback revision to the selected native revision changes
native SSH preparation and its direct documentation/specification only.
Image Dockerfiles, shipped Rust crates, dependency locks and notice inputs
are unchanged. Reusing these exact images retains H's byte-audited notices
and inventories; no image rebuild or new ARM64 image qualification is claimed.

## I — normal Windows installation and active-work reconnect

With the owner's approval, the existing Desktop client connection was
disconnected while its container and persistent Codex server remained running.
An immediate client reconnect briefly held the old executable again. The new
installed `spacesuit launch --project <existing-project> --format json`
refreshed the managed SSH alias, and the existing installer completed its
ordinary retry after the finite preparation process exited.

The normal `spacesuit --version --format json` now resolves to the user
installation and reports the selected source above. The installer removed
the previous executable and retired its transaction. No persistent
`spacesuit.exe` process remains. The existing container ID/start time and
Codex server PID/start time were unchanged; Codex was not updated.

Desktop reconnected through direct OpenSSH. The owner's existing task was
restored to pinned and opened. Its same in-flight turn remained active across
the reconnect and subsequently completed with no error. No task content or
credentials are retained in this report. I is complete.

## J — available artifact checks

The following commands used the two fixed Windows packages above and one
new disposable installation root on the existing Windows host:

```text
<candidate>/spacesuit-setup.exe install --root <disposable-root>
<candidate>/spacesuit-setup.exe install --root <disposable-root>
<rollback>/spacesuit-setup.exe install --root <disposable-root>
<candidate>/spacesuit-setup.exe install --root <disposable-root>
<candidate>/spacesuit-setup.exe uninstall --root <disposable-root>
```

Fresh installation, repeated installation, rollback, upgrade and uninstall
pass. Each installed CLI's structured version identifies the expected source;
the final generated PowerShell completion matches the installed completion.
Uninstall removes the temporary installation, restores the user PATH exactly,
leaves machine PATH unchanged, and preserves the normal installed candidate.
This is a fresh installation root, not a new clean Windows machine. No manual
filesystem deletion or persistent runtime fixture was needed for these checks.

The unchanged `Verify native candidate executables and fresh SSH identity`
step from `.github/workflows/release-candidate.yml` was run with the exact
three image IDs above. Hub and Controller help, Controller Docker CLI 29.8.1,
Hub key generation, development UID 1000, absence of baked host keys, fresh
keys, authenticated loopback SSH, and `codex --version` / account lookup
through SSH all pass. Codex reports 0.157.0. The upstream read-only PATH-alias
warning remains visible and does not fail those commands. All five temporary
containers use `--rm --network none`; no additional container remains.

Hosted Mac [run 36169983577]([historical workflow run])
checks out the exact native source above with `package_precheck=true`.
Both native architectures pass formatting, strict workspace Clippy, 1,131
Rust tests with 19 existing opt-in tests ignored, and
`bash tests/platform/macos/package-smoke.sh`. Both logs contain their native
architecture's successful unsigned package assertion.

The existing Mac precheck tests package identity, notices, architecture,
completion syntax, tamper rejection, repeated installation and ownership-safe
uninstall. It deletes its unsigned packages at exit and does not retain a
final Mac artifact or exercise a different-version rollback. Those are
package-path checks, not signed-artifact or physical-runtime qualification.

J therefore has passing Windows lifecycle and local AMD64 image results,
with final cross-platform artifacts still open. Signing/notarization, public
distribution, remaining physical cells and the other owner-deferred ledger
items retain their separate boundaries. No final release is published or
certified by these prechecks. Final committed-source specification validation
is recorded with the pull request for this report.
