[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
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

$name = "spacesuit-$version-windows-x86_64"
$root = Join-Path $output $name
$payload = Join-Path $root 'payload'
New-Item -ItemType Directory -Path $payload | Out-Null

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

$artifacts = @(
    'LICENSE'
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
    schema = 'spacesuit.release-package/v2'
    productVersion = $version
    sourceRevision = $revision.Trim()
    target = 'x86_64-pc-windows-msvc'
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
