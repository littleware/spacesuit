# TC-SEC-PLATFORM-009: bind the real packaging call to the pinned signing API.
$ErrorActionPreference = 'Stop'
Import-Module ArtifactSigning -RequiredVersion 0.1.20
$metadata = [Management.Automation.CommandMetadata]::new((Get-Command Invoke-ArtifactSigning))
$parameters = [Management.Automation.ProxyCommand]::GetParamBlock($metadata)
# A script-local probe uses Microsoft's parameter contract without signing anything.
$bindingProbe = [scriptblock]::Create(
    '[CmdletBinding()] param(' + $parameters + ') $PSBoundParameters')
$package = Join-Path $PSScriptRoot '../../../packaging/windows/package.ps1'
$ast = [Management.Automation.Language.Parser]::ParseFile($package, [ref]$null, [ref]$null)
$calls = @($ast.FindAll({
    param($node)
    $node -is [Management.Automation.Language.CommandAst] -and
        $node.GetCommandName() -eq 'Invoke-ArtifactSigning'
}, $true))
if ($calls.Count -ne 1) { throw 'Expected one packaging signing call.' }
$SigningEndpoint = 'https://wus2.codesigning.azure.net/'
$SigningAccount = 'binding-probe'
$CertificateProfile = 'binding-probe'
$root = 'C:\binding-probe'
$arguments = $calls[0].Extent.Text.Substring($calls[0].CommandElements[0].Extent.Text.Length)
$bound = & ([scriptblock]::Create('& $bindingProbe' + $arguments))
if ($bound.ContainsKey('Files') -or -not $bound.FilesFolderRecurse.IsPresent -or
    $bound.FilesFolder -cne $root) {
    throw 'Signing must recursively select only the package folder, without positional file inputs.'
}
Write-Output 'Pinned ArtifactSigning parameter binding passed; no signing request was made.'
