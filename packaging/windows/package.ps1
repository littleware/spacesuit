[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $OutputDirectory,
    [switch] $Sign,
    [string] $SigningEndpoint = $env:AZURE_SIGNING_ENDPOINT,
    [string] $SigningAccount = $env:AZURE_SIGNING_ACCOUNT,
    [string] $CertificateProfile = $env:AZURE_SIGNING_PROFILE,
    [string] $SignerSubject = $env:WINDOWS_SIGNER_SUBJECT
)

$ErrorActionPreference = 'Stop'
if ($Sign) {
    if (-not $IsWindows) { throw 'Release signing requires native Windows.' }
    if ([string]::IsNullOrWhiteSpace($SigningEndpoint) -or
        [string]::IsNullOrWhiteSpace($SigningAccount) -or
        [string]::IsNullOrWhiteSpace($CertificateProfile) -or
        [string]::IsNullOrWhiteSpace($SignerSubject)) {
        throw 'Signed packaging requires the Azure endpoint, account, certificate profile and expected publisher subject.'
    }
    if ($SigningEndpoint -notmatch '^https://[a-z0-9]+\.codesigning\.azure\.net/?$') {
        throw 'Use the regional Azure Artifact Signing HTTPS endpoint.'
    }
    Import-Module ArtifactSigning -RequiredVersion 0.1.20 -ErrorAction Stop
}
$repository = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$output = [IO.Path]::GetFullPath($OutputDirectory)
$sourceStatus = git -C $repository status --porcelain --untracked-files=all
if ($LASTEXITCODE -ne 0) {
    throw 'Git source status discovery failed.'
}
if ($sourceStatus) {
    throw 'Release packaging requires a clean tracked and untracked source tree.'
}
if (Test-Path -LiteralPath $output) {
    throw 'The package output directory must not already exist.'
}
$noticePath = Join-Path $repository 'target/notice-tools/bin/cargo-about.exe'
$noticeTool = & $noticePath --version 2>$null
if ($LASTEXITCODE -ne 0 -or $noticeTool -ne 'cargo-about 0.9.3') {
    throw 'Packaging requires cargo-about 0.9.3; run python -B release/cargo-about/build.py.'
}
$rustRoot = rustc --print sysroot
if ($LASTEXITCODE -ne 0) { throw 'Rust toolchain discovery failed.' }
$rustNotices = Join-Path $rustRoot.Trim() 'share/doc/rust/COPYRIGHT-library.html'
if (-not (Test-Path -LiteralPath $rustNotices -PathType Leaf)) {
    throw 'The selected Rust toolchain is missing its library attributions.'
}
$metadata = cargo metadata --manifest-path (Join-Path $repository 'Cargo.toml') --no-deps --format-version 1 |
    ConvertFrom-Json -Depth 20
if ($LASTEXITCODE -ne 0) {
    throw 'Cargo metadata failed.'
}
$version = ($metadata.packages | Where-Object name -EQ 'spacesuit-cli').version
$revision = git -C $repository rev-parse HEAD
if ($LASTEXITCODE -ne 0) {
    throw 'Git revision discovery failed.'
}

$name = "spacesuit-$version-windows-x86_64"
$root = Join-Path $output $name
$payload = Join-Path $root 'payload'
New-Item -ItemType Directory -Path $payload | Out-Null
$bundleArguments = @('--output', (Join-Path $payload 'collaboration.bundle.json'))
if ($env:SPACESUIT_COLLABORATION_BUNDLE) {
    $bundleArguments += @('--source-bundle', $env:SPACESUIT_COLLABORATION_BUNDLE)
}
python (Join-Path $repository 'packaging/collaboration/build_bundle.py') @bundleArguments | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'The fixed Linux collaboration payload build failed.' }
$notices = Join-Path $root 'THIRD_PARTY_NOTICES.txt'
& $noticePath generate --manifest-path (Join-Path $repository 'Cargo.toml') --workspace --all-features --locked --fail `
    --config (Join-Path $repository 'release/about.toml') --output-file $notices `
    (Join-Path $repository 'release/third-party-notices.hbs')
if ($LASTEXITCODE -ne 0) { throw 'Dependency notice generation failed.' }
$noticeText = Get-Content -LiteralPath $notices -Raw -Encoding utf8
if ([string]::IsNullOrWhiteSpace($noticeText) -or $noticeText.Contains('<copyright holders>')) {
    throw 'Dependency notices are empty or contain unresolved copyright attributions.'
}
Copy-Item -LiteralPath $rustNotices -Destination (Join-Path $root 'RUST_LIBRARY_LICENSES.html')

$priorSourceRevision = $env:SPACESUIT_SOURCE_REVISION
$priorBuildId = $env:SPACESUIT_BUILD_ID
try {
    $env:SPACESUIT_SOURCE_REVISION = $revision.Trim()
    $env:SPACESUIT_BUILD_ID = "release-$version-$($revision.Trim().Substring(0, 12))"
    cargo build --manifest-path (Join-Path $repository 'Cargo.toml') --locked --release --package spacesuit-cli --bins
    if ($LASTEXITCODE -ne 0) {
        throw 'The native release build failed.'
    }
}
finally {
    $env:SPACESUIT_SOURCE_REVISION = $priorSourceRevision
    $env:SPACESUIT_BUILD_ID = $priorBuildId
}

$binary = Join-Path $repository 'target\release\spacesuit.exe'
$setup = Join-Path $repository 'target\release\spacesuit-setup.exe'
Copy-Item -LiteralPath $binary -Destination (Join-Path $payload 'spacesuit.exe')
Copy-Item -LiteralPath $setup -Destination (Join-Path $root 'spacesuit-setup.exe')
Copy-Item -LiteralPath (Join-Path $repository 'LICENSE') -Destination (Join-Path $root 'LICENSE')
& $binary completion powershell |
    Set-Content -LiteralPath (Join-Path $payload 'spacesuit.ps1') -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) {
    throw 'PowerShell completion generation failed.'
}

if ($Sign) {
    Invoke-ArtifactSigning -Endpoint $SigningEndpoint -CodeSigningAccountName $SigningAccount `
        -CertificateProfileName $CertificateProfile -FilesFolder $root `
        -FilesFolderFilter 'exe' -FilesFolderRecurse -FileDigest SHA256 `
        -TimestampRfc3161 'http://timestamp.acs.microsoft.com' -TimestampDigest SHA256
    foreach ($executable in @((Join-Path $payload 'spacesuit.exe'), (Join-Path $root 'spacesuit-setup.exe'))) {
        $signature = Get-AuthenticodeSignature -LiteralPath $executable
        if ($signature.Status -ne 'Valid' -or $null -eq $signature.TimeStamperCertificate -or
            $signature.SignerCertificate.Subject -cne $SignerSubject) {
            throw 'The signed executable failed publisher, timestamp or Authenticode verification.'
        }
    }
}

# Sign first: the manifest and ZIP must identify the final signed bytes.
$artifacts = @(
    'LICENSE'
    'THIRD_PARTY_NOTICES.txt'
    'RUST_LIBRARY_LICENSES.html'
    'spacesuit-setup.exe'
    'payload/spacesuit.exe'
    'payload/spacesuit.ps1'
    'payload/collaboration.bundle.json'
) | ForEach-Object {
    $relative = $_
    $path = Join-Path $root ($relative.Replace('/', '\'))
    [ordered]@{
        path = $relative
        sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}

[ordered]@{
    schema = 'spacesuit.release-package/v2'
    productVersion = $version
    sourceRevision = $revision.Trim()
    target = 'x86_64-pc-windows-msvc'
    distributionTrust = $(if ($Sign) { 'authenticode' } else { 'unsigned-precheck' })
    firstPartyExecutables = @('spacesuit-setup.exe', 'payload/spacesuit.exe')
    files = $artifacts
} | ConvertTo-Json -Depth 10 |
    Set-Content -LiteralPath (Join-Path $root 'release-manifest.json') -Encoding utf8NoBOM

$archive = Join-Path $output "$name.zip"
Compress-Archive -Path (Join-Path $root '*') -DestinationPath $archive -CompressionLevel Optimal
$archiveHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$archive.sha256" -Encoding ascii -NoNewline -Value "$archiveHash  $name.zip"

[ordered]@{
    archive = $archive
    sha256 = $archiveHash
    manifest = Join-Path $root 'release-manifest.json'
} | ConvertTo-Json -Compress
