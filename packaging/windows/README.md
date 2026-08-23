# Windows package

`package.ps1` builds the two native Rust executables, generates data-only
PowerShell completion from the exact CLI registry, and creates one portable
x64 ZIP plus its SHA-256 file and release manifest.

Run it from native PowerShell with a new output directory:

```powershell
./packaging/windows/package.ps1 -OutputDirectory ./dist/windows
```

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
