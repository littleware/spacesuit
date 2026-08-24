[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $OutputDirectory,

    [Parameter(Mandatory)]
    [string] $ImageCompatibilityManifest,

    [Parameter(Mandatory)]
    [string] $CodexVersion
)

$ErrorActionPreference = 'Stop'
$repository = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$output = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $output) {
    throw 'The package output directory must not already exist.'
}
if ($CodexVersion -notmatch '^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$') {
    throw 'CodexVersion must be one exact SemVer release.'
}
$imageManifestPath = [IO.Path]::GetFullPath($ImageCompatibilityManifest)
if (-not (Test-Path -LiteralPath $imageManifestPath -PathType Leaf)) {
    throw 'The image compatibility manifest must be an existing regular file.'
}
$imageManifest = Get-Content -LiteralPath $imageManifestPath -Raw | ConvertFrom-Json -Depth 10
$expectedImageFields = @(
    'authenticityBinding'
    'contractVersion'
    'imageDigest'
    'imageReference'
    'platforms'
    'verificationEvidenceDigest'
)
$actualImageFields = @($imageManifest.PSObject.Properties.Name | Sort-Object)
if ((Compare-Object $expectedImageFields $actualImageFields).Count -ne 0 -or
    $imageManifest.contractVersion -ne 'spacesuit.image-compatibility/v1' -or
    $imageManifest.authenticityBinding -ne 'signed-installed-binary' -or
    $imageManifest.imageReference -notmatch '^\S+$' -or
    $imageManifest.imageDigest -notmatch '^sha256:[0-9a-f]{64}$' -or
    $imageManifest.verificationEvidenceDigest -notmatch '^sha256:[0-9a-f]{64}$' -or
    @($imageManifest.platforms).Count -ne 2 -or
    (Compare-Object @('linux/amd64', 'linux/arm64') @($imageManifest.platforms | Sort-Object)).Count -ne 0) {
    throw 'The image compatibility manifest does not match the closed release contract.'
}
$imageManifestJson = $imageManifest | ConvertTo-Json -Depth 10 -Compress
$imageManifestDigest = [Convert]::ToHexString(
    [Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($imageManifestJson))
).ToLowerInvariant()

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

$priorImageManifest = $env:SPACESUIT_IMAGE_COMPATIBILITY_MANIFEST
$priorCodexVersion = $env:SPACESUIT_PINNED_CODEX_VERSION
$priorSourceRevision = $env:SPACESUIT_SOURCE_REVISION
$priorBuildId = $env:SPACESUIT_BUILD_ID
try {
    $env:SPACESUIT_IMAGE_COMPATIBILITY_MANIFEST = $imageManifestJson
    $env:SPACESUIT_PINNED_CODEX_VERSION = $CodexVersion
    $env:SPACESUIT_SOURCE_REVISION = $revision.Trim()
    $env:SPACESUIT_BUILD_ID = "release-$version-$($revision.Trim().Substring(0, 12))"
    cargo build --manifest-path (Join-Path $repository 'Cargo.toml') --locked --release --package spacesuit-cli --bins
    if ($LASTEXITCODE -ne 0) {
        throw 'The native release build failed.'
    }
}
finally {
    $env:SPACESUIT_IMAGE_COMPATIBILITY_MANIFEST = $priorImageManifest
    $env:SPACESUIT_PINNED_CODEX_VERSION = $priorCodexVersion
    $env:SPACESUIT_SOURCE_REVISION = $priorSourceRevision
    $env:SPACESUIT_BUILD_ID = $priorBuildId
}

$name = "spacesuit-$version-windows-x86_64"
$root = Join-Path $output $name
$payload = Join-Path $root 'payload'
New-Item -ItemType Directory -Path $payload | Out-Null

$binary = Join-Path $repository 'target\release\spacesuit.exe'
$setup = Join-Path $repository 'target\release\spacesuit-setup.exe'
Copy-Item -LiteralPath $binary -Destination (Join-Path $payload 'spacesuit.exe')
Copy-Item -LiteralPath $setup -Destination (Join-Path $root 'spacesuit-setup.exe')
Copy-Item -LiteralPath (Join-Path $repository 'LICENSE') -Destination (Join-Path $root 'LICENSE')
Set-Content -LiteralPath (Join-Path $root 'image-compatibility-manifest.json') -Encoding utf8NoBOM -NoNewline -Value $imageManifestJson

& $binary completion powershell |
    Set-Content -LiteralPath (Join-Path $payload 'spacesuit.ps1') -Encoding utf8NoBOM
if ($LASTEXITCODE -ne 0) {
    throw 'PowerShell completion generation failed.'
}

$artifacts = @(
    'LICENSE'
    'image-compatibility-manifest.json'
    'spacesuit-setup.exe'
    'payload/spacesuit.exe'
    'payload/spacesuit.ps1'
) | ForEach-Object {
    $relative = $_
    $path = Join-Path $root ($relative.Replace('/', '\'))
    [ordered]@{
        path = $relative
        sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}

[ordered]@{
    schema = 'spacesuit.release-package/v1'
    productVersion = $version
    sourceRevision = $revision.Trim()
    target = 'x86_64-pc-windows-msvc'
    codexVersion = $CodexVersion
    imageCompatibilityManifestDigest = "sha256:$imageManifestDigest"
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
