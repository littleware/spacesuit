# Windows package

`package.ps1` builds the two native Rust executables, generates data-only
PowerShell completion from the exact CLI registry, and creates one portable
x64 ZIP plus its SHA-256 file and release manifest.

Run it from native PowerShell with a new output directory:

```powershell
./packaging/windows/package.ps1 `
  -OutputDirectory ./dist/windows `
  -ImageCompatibilityManifest ./release/image-compatibility-manifest.json `
  -CodexVersion 0.149.0
```

The required compatibility manifest is the release pipeline's closed,
verified binding for the pinned multi-architecture environment image. The
script embeds that exact canonical JSON in `spacesuit.exe` and publishes the
same file and digest beside the package manifest; invalid or incomplete input
fails before compilation.
`CodexVersion` is one exact upstream SemVer and becomes the generated
configuration default for that Spacesuit release; `latest` is never embedded
in a release package.

After verifying the archive digest and release signature, extract it and run:

```powershell
./spacesuit-setup.exe install
```

The default installation is under the current user's LocalAppData. Setup does
not edit the PowerShell profile or machine PATH. Import the installed
`completions/spacesuit.ps1` explicitly from the user's preferred profile
management. To remove only manifest-proven application files while preserving
unrelated files and Spacesuit state, run the setup executable from the
verified package again:

```powershell
./spacesuit-setup.exe uninstall
```
