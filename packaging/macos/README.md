# macOS package

`package.sh` builds only the two native Rust executables and data files,
generates Bash and Zsh completion from that exact CLI, and creates one native
DMG for the Mac running the build. Packaging refuses a dirty source tree, and
records that clean checkout's exact revision in the release manifest. The
setup executable embeds the hashes and destinations of the payload it is
allowed to install, so replacing a payload file makes setup fail before it
creates an ownership manifest or installs an executable.

Assembly requires Python 3.11+. Set `SPACESUIT_COLLABORATION_BUNDLE` to a bundle
built from the same clean release revision to verify and reuse it; otherwise
Docker Linux amd64/arm64 support is required to build both static targets. Quick
macOS packaging CI builds the payload on Linux and freezes the same source
revision for both native Mac jobs. The packager checks the closed manifest,
versions, target architectures, static ELF files, modes, sizes and digests. The hashed
`collaboration.bundle.json` is installed as data only. Explicit project opt-in
materializes its worker, command and communication skill into existing
containers; default installation creates no collaboration host command or
runtime process.

For a prebuilt bundle, also set `SPACESUIT_COLLABORATION_BINDING` from the
trusted producer job for the same clean commit. It hashes the full Git revision,
a zero byte and the exact bundle bytes. Obtain this value through the job output
independently of the downloaded payload. A checksum supplied with an untrusted
file cannot establish its origin. Local builds can omit both variables.

Build the packaging-only notice tool from the repository root before assembly.

```bash
python3 -B release/cargo-about/build.py
```

The build checks the upstream archive digest and uses the reviewed lockfile in
`release/cargo-about`. Packaging reads the resulting tool from `target/notice-tools`.

The DMG includes `THIRD_PARTY_NOTICES.txt`, with the locked workspace's
dependency inventory, actual license texts and source links, plus
`RUST_LIBRARY_LICENSES.html` from the selected Rust toolchain. Both files are
hashed in the release manifest. Notice generation may retrieve missing license
files from the dependencies' recorded upstream commits; their configured
hashes must match. For temporary HTTP failures (429, 500, 502, 503 or 504),
the packager retries notice generation after 5 seconds and then 15 seconds.
Missing licenses, checksum mismatches and unresolved attributions block
signing. Generated notice text remains in the package output.

A release build requires a Developer ID Application identity and a notarytool
keychain profile. The script signs both executables and the DMG, waits for
Apple notarization, staples and validates the ticket, and requires Gatekeeper
to accept the DMG:

```bash
bash packaging/macos/package.sh \
  --output-directory dist/macos-arm64 \
  --signing-identity 'Developer ID Application: Example (TEAMID)' \
  --notary-profile spacesuit-release
```

The native package and project image are independently versioned. `spacesuit
init` scaffolds the documented stable image channel in the new project's
`.devcontainer/spacesuit.compose.yaml`. After initialization, the project owns
that visible, replaceable choice; runtime commands do not impose an image or
Codex version.

The explicitly named `--unsigned-precheck` mode exists only for bounded CI
checks on GitHub-hosted Macs. Its artifact name and manifest say
`unsigned-precheck`; it is not a releasable package and cannot be combined
with signing or notarization arguments.

After verifying a release DMG and its `.sha256` file, open the DMG and run:

```bash
./spacesuit-setup install
```

Running `install` from a newer verified package updates the existing
installation; running it from an older verified package rolls it back. Both
paths use the same durable transaction and ownership checks.

The default destination is the current user's Application Support directory.
Setup never requests elevation and does not edit shell startup files or PATH.
Add the installed `bin` directory to the user PATH, source
`completions/spacesuit.bash` from Bash, or add the installed completion
directory to Zsh's `fpath` according to the user's own shell configuration.
Run the verified package's setup executable with `uninstall` to remove only
manifest-proven application files while preserving unrelated files and
Spacesuit project/state data. Install, update, and uninstall use a durable
transaction record so the next setup invocation safely finishes or rolls back
an operation interrupted by process or machine failure.
