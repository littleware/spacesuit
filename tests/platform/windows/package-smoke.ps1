# TC-ACC-PLATFORM-001 / TC-SEC-PLATFORM-009: verify and exercise the frozen ZIP.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Archive,
    [Parameter(Mandatory)][string] $Revision,
    [Parameter(Mandatory)][string] $ProductVersion,
    [switch] $RequireSigned,
    [string] $SignerSubject = $env:WINDOWS_SIGNER_SUBJECT
)
$ErrorActionPreference = 'Stop'
if ($RequireSigned -and [string]::IsNullOrWhiteSpace($SignerSubject)) {
    throw 'Signed verification requires the expected publisher subject.'
}
$archivePath = (Resolve-Path -LiteralPath $Archive).Path
$expected = ((Get-Content -LiteralPath "$archivePath.sha256" -Raw).Trim() -split '\s+')[0]
if ((Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expected) {
    throw 'Windows archive checksum mismatch.'
}
$files = @('LICENSE', 'THIRD_PARTY_NOTICES.txt', 'RUST_LIBRARY_LICENSES.html',
    'spacesuit-setup.exe', 'payload/spacesuit.exe', 'payload/spacesuit.ps1',
    'payload/collaboration.bundle.json')
$zip = [IO.Compression.ZipFile]::OpenRead($archivePath)
try {
    $names = @($zip.Entries.FullName)
    if ($names.Count -ne $files.Count + 1 -or
        @($names | Sort-Object -Unique).Count -ne $names.Count -or
        @(Compare-Object ($files + 'release-manifest.json') $names -CaseSensitive).Count) {
        throw 'Windows archive differs from the closed package layout.'
    }
}
finally { $zip.Dispose() }
$temporaryBase = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$scratch = Join-Path $temporaryBase ('spacesuit-package-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$expanded = Join-Path $scratch 'package'
$root = Join-Path $scratch 'Spacesuit install check'
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
try {
    Expand-Archive -LiteralPath $archivePath -DestinationPath $expanded
    $manifest = Get-Content -LiteralPath (Join-Path $expanded 'release-manifest.json') -Raw |
        ConvertFrom-Json -Depth 20
    if ($manifest.schema -cne 'spacesuit.release-package/v2' -or
        $manifest.sourceRevision -cne $Revision -or $manifest.productVersion -cne $ProductVersion -or
        $manifest.target -cne 'x86_64-pc-windows-msvc' -or
        $manifest.files.Count -ne $files.Count -or
        @(Compare-Object $files @($manifest.files.path) -CaseSensitive).Count -or
        @(Compare-Object @('spacesuit-setup.exe', 'payload/spacesuit.exe') @($manifest.firstPartyExecutables) -CaseSensitive).Count) {
        throw 'Windows manifest identity or inventory mismatch.'
    }
    foreach ($file in $manifest.files) {
        $path = Join-Path $expanded $file.path
        if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -cne $file.sha256) {
            throw 'Windows payload checksum mismatch.'
        }
    }
    if ($RequireSigned) {
        if ($manifest.distributionTrust -cne 'authenticode') { throw 'A signed Windows package is required.' }
        foreach ($file in $manifest.firstPartyExecutables) {
            $signature = Get-AuthenticodeSignature -LiteralPath (Join-Path $expanded $file)
            if ($signature.Status -ne 'Valid' -or $null -eq $signature.TimeStamperCertificate -or
                $signature.SignerCertificate.Subject -cne $SignerSubject) {
                throw 'Windows publisher, timestamp or signature verification failed.'
            }
        }
    }
    $setup = Join-Path $expanded 'spacesuit-setup.exe'
    $bin = Join-Path $root 'bin'
    try {
        foreach ($attempt in 1..2) {
            & $setup install --root $root
            if ($LASTEXITCODE -ne 0) { throw 'Windows installation failed.' }
            $registeredPath = [Environment]::GetEnvironmentVariable('Path', 'User')
            if (@(($registeredPath -split ';') | Where-Object { $_ -ieq $bin }).Count -ne 1) {
                throw 'Installed bin must occur exactly once on user PATH.'
            }
            $versionJson = & (Join-Path $bin 'spacesuit.exe') --version --format json
            if ($LASTEXITCODE -ne 0) { throw 'Installed command did not run.' }
            $identity = ($versionJson | ConvertFrom-Json -Depth 20).product
            if ($identity.sourceRevision -cne $Revision -or $identity.productVersion -cne $ProductVersion -or
                $identity.targetOs -cne 'windows' -or $identity.targetArchitecture -cne 'amd64') {
                throw 'Installed command does not match the frozen Windows build.'
            }
            if ([Environment]::GetEnvironmentVariable('Path', 'Machine') -cne $machinePath) {
                throw 'Installation changed machine PATH.'
            }
        }
    }
    finally {
        if (Test-Path -LiteralPath (Join-Path $root 'install-manifest.json')) {
            & $setup uninstall --root $root
            if ($LASTEXITCODE -ne 0) { throw 'Owned installation cleanup failed.' }
        }
    }
    if (Test-Path -LiteralPath $root) { throw 'Uninstall left owned installation files behind.' }
    if ([Environment]::GetEnvironmentVariable('Path', 'User') -cne $userPath -or
        [Environment]::GetEnvironmentVariable('Path', 'Machine') -cne $machinePath) {
        throw 'Uninstall did not restore the original PATH values.'
    }
    Write-Output 'Windows package integrity, installation, reinstall and removal passed.'
}
finally {
    # This invocation created the entire scratch tree; validate its boundary before removal.
    $resolvedScratch = [IO.Path]::GetFullPath($scratch)
    if (-not $resolvedScratch.StartsWith($temporaryBase, [StringComparison]::OrdinalIgnoreCase) -or
        [IO.Path]::GetFileName($resolvedScratch) -notmatch '^spacesuit-package-[a-f0-9]{32}$') {
        throw 'Refusing cleanup outside the owned package scratch directory.'
    }
    if (Test-Path -LiteralPath $root) {
        Write-Warning 'Package check retained its scratch directory because installation cleanup is incomplete.'
    }
    else {
        Remove-Item -LiteralPath $resolvedScratch -Recurse -Force
    }
}
