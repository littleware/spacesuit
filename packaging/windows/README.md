# Windows package

`package.ps1` builds the two native Rust executables, generates data-only
PowerShell completion from the exact CLI registry, and creates one portable
x64 ZIP plus its SHA-256 file and release manifest.

Release assembly runs `packaging/collaboration/build_bundle.py` with Python 3.11+.
Set `SPACESUIT_COLLABORATION_BUNDLE` to a bundle built from the same clean release
revision to verify and reuse it; otherwise Docker's Linux amd64/arm64 support is
required to build the fixed static worker, agent command and communication skill.
Candidate CI builds both targets on Linux from the frozen source revision and
transfers that artifact to Windows packaging. The packager checks the closed
manifest, versions, target architectures, static ELF files, modes, sizes and
digests before including any prebuilt bundle. The
manifest-hashed `collaboration.bundle.json` is installed as data only. Project
launch can materialize it into existing containers after explicit opt-in;
ordinary installation adds no collaboration host executable or runtime process.

For a prebuilt bundle, also set `SPACESUIT_COLLABORATION_BINDING` from the
trusted producer job for the same clean commit. It hashes the full Git revision,
a zero byte and the exact bundle bytes. Obtain this value through the job output
independently of the downloaded payload. A checksum supplied with an untrusted
file cannot establish its origin. Local builds can omit both variables.

Packaging also requires `cargo-about` 0.9.3:

```powershell
python -B release/cargo-about/build.py
```

The build checks the upstream archive digest and uses the reviewed lockfile in
`release/cargo-about`. Packaging reads the resulting tool from `target/notice-tools`.

The archive includes `THIRD_PARTY_NOTICES.txt`, with the locked workspace's
dependency inventory, actual license texts and source links, plus
`RUST_LIBRARY_LICENSES.html` from the selected Rust toolchain. Both files are
hashed in the release manifest. Notice generation may retrieve missing license
files from the dependencies' recorded upstream commits; their configured
hashes must match. For temporary HTTP failures (429, 500, 502, 503 or 504),
the packager retries notice generation after 5 seconds and then 15 seconds.
Missing licenses, checksum mismatches and unresolved attributions block
signing. Generated notice text remains in the package output.

Run it from native PowerShell with a new output directory:

```powershell
./packaging/windows/package.ps1 -OutputDirectory ./dist/windows
```

Release packaging requires a clean tracked and untracked source tree so the
embedded source revision identifies the exact package contents.

The native package and project image are independently versioned. `spacesuit
init` scaffolds the documented stable image channel in the new project's
`.devcontainer/spacesuit.compose.yaml`, where it is visible and replaceable.
After initialization, `launch` reads only that project-owned Compose service;
it does not impose a controller, image, or Codex version string.

After verifying the archive digest and release signature, extract it and run:

```powershell
./spacesuit-setup.exe install
```

Running `install` from a newer verified package updates the existing
installation transactionally. Running it from an older verified package is
the rollback path. If an update is interrupted, the next setup invocation
restores or completes the exact package-owned files before proceeding.

The default installation is under the current user's LocalAppData. Setup adds
the installed `bin` directory to the current-user PATH without elevation; open
a new terminal after installation. It preserves unrelated entries, never edits
the machine PATH, and removes the entry on uninstall only when setup added it.
Setup does not edit the PowerShell profile. Import the installed
`completions/spacesuit.ps1` explicitly from the user's preferred profile
management. To remove only manifest-proven application files and the owned
PATH entry while preserving unrelated files and Spacesuit state, run the setup
executable from the verified package again:

```powershell
./spacesuit-setup.exe uninstall
```
