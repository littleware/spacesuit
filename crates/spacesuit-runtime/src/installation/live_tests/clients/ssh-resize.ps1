# TC-ACC-BACKEND-KUBERNETES-001 / K05: one native SSH terminal, two sizes.
# Run only in a fresh hidden console. Keep terminal contents in memory.
param([Parameter(Mandatory)][string]$SshAlias, [Parameter(Mandatory)][string]$ResultPath)
$ErrorActionPreference = 'Stop'
$child = $null
$result = [ordered]@{ passed = $false; stage = 'prepare'; initial = $null; resized = $null; sameShell = $false; forcedCleanup = $false }

function Wait-Size([string]$Phase) {
    $pattern = 'SS_TTY_' + $nonce + '_' + $Phase + ' ([0-9]+) ([0-9]+) ([0-9]+)'
    while ($clock.Elapsed.TotalSeconds -lt 90) {
        $width = $raw.BufferSize.Width
        $bottom = [Math]::Min($raw.BufferSize.Height - 1, $raw.CursorPosition.Y + 2)
        $top = [Math]::Max(0, $bottom - 80)
        if ($width * ($bottom - $top + 1) -gt 65536) { throw 'Console bound exceeded' }
        $cells = $raw.GetBufferContents([Management.Automation.Host.Rectangle]::new(0, $top, $width - 1, $bottom))
        $text = [Text.StringBuilder]::new()
        for ($row = 0; $row -lt $cells.GetLength(0); $row++) {
            for ($column = 0; $column -lt $width; $column++) { $null = $text.Append($cells[$row, $column].Character) }
            $null = $text.AppendLine()
        }
        if ($text.ToString() -match $pattern) { return @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3]) }
        if ($child.HasExited) { throw 'SSH exited before observation' }
        Start-Sleep -Milliseconds 20
    }
    throw 'Terminal observation deadline expired'
}

try {
    if (-not $IsWindows -or [Console]::IsInputRedirected -or [Console]::IsOutputRedirected) { throw 'Dedicated console required' }
    if (Test-Path -LiteralPath $ResultPath) { throw 'Result already exists' }
    $raw = $Host.UI.RawUI
    $initial = $raw.WindowSize
    if ($initial.Width -lt 80 -or $initial.Height -lt 12) { throw 'Console is too small' }
    $final = [Management.Automation.Host.Size]::new($initial.Width - 8, $initial.Height - 3)
    $nonce = [Guid]::NewGuid().ToString('N')
    # A bounded observer in the same shell; intermediate resize events cannot pass.
    $remote = @'
set -eu
test -t 0 && test -t 1
printf "SS_TTY_{0}_BEFORE %s %s\n" "$$" "$(stty size)"
i=0
while [ "$i" -lt 400 ]; do
  size="$(stty size)"
  if [ "$size" = "{1} {2}" ]; then
    printf "SS_TTY_{0}_AFTER %s %s\n" "$$" "$size"
    exit 0
  fi
  i=$((i+1))
  sleep 0.05
done
exit 1
'@ -f $nonce, $final.Height, $final.Width
    $remote = $remote.Replace("`r`n", "`n")
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = (Get-Command ssh -CommandType Application).Source
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $false
    foreach ($argument in @('-tt', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=30', $SshAlias, "/bin/sh -c '$remote'")) { $start.ArgumentList.Add($argument) }
    $result.stage = 'initial'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $child = [Diagnostics.Process]::Start($start)
    $before = Wait-Size 'BEFORE'
    if ($before[1] -ne $initial.Height -or $before[2] -ne $initial.Width) { throw 'Initial terminal dimensions differ' }
    $result.initial = @($before[1], $before[2])
    $result.stage = 'resize'
    $raw.WindowSize = $final
    $raw.BufferSize = [Management.Automation.Host.Size]::new($final.Width, $raw.BufferSize.Height)
    if ($raw.WindowSize.Width -ne $final.Width -or $raw.WindowSize.Height -ne $final.Height) { throw 'Console resize did not apply' }
    $after = Wait-Size 'AFTER'
    if ($after[0] -ne $before[0] -or $after[1] -ne $final.Height -or $after[2] -ne $final.Width) { throw 'Remote terminal resize differs' }
    $result.resized = @($after[1], $after[2])
    $result.sameShell = $true
    $result.stage = 'exit'
    if (-not $child.WaitForExit(5000) -or $child.ExitCode -ne 0) { throw 'SSH did not exit successfully' }
    $result.stage = 'complete'
    $result.passed = $true
} catch {
    # Exception messages can contain private paths or connection details.
    $result.failure = $_.Exception.GetType().Name
} finally {
    if ($child) {
        if (-not $child.HasExited) {
            $result.forcedCleanup = $true
            $result.passed = $false
            $child.Kill($true)
            if (-not $child.WaitForExit(5000)) { throw 'Owned SSH cleanup failed' }
        }
        $child.Dispose()
    }
}
$bytes = [Text.Encoding]::UTF8.GetBytes(($result | ConvertTo-Json -Compress))
$file = [IO.File]::Open($ResultPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
try { $file.Write($bytes) } finally { $file.Dispose() }
if (-not $result.passed) { exit 1 }
