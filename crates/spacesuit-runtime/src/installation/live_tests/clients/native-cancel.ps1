# TC-INT-BACKEND-KUBERNETES-001 / K05: one actual Ctrl+C in an owned console.
param([string]$Executable, [string]$ArgumentsJson, [string]$TriggerPath, [string]$ResultPath)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NativeCancelConsole {
  [DllImport("kernel32.dll", SetLastError=true)] public static extern uint GetConsoleProcessList(uint[] ids, uint size);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool ignore);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool GenerateConsoleCtrlEvent(uint kind, uint group);
}
'@
function Assert-Console([uint[]]$Expected) {
    $ids = [uint[]]::new(8)
    $count = [NativeCancelConsole]::GetConsoleProcessList($ids, $ids.Length)
    if ($count -ne $Expected.Length -or $count -gt $ids.Length) { throw 'Console ownership differs' }
    if (Compare-Object ($ids[0..($count - 1)] | Sort-Object) ($Expected | Sort-Object)) { throw 'Console process differs' }
}
$child = $null
$drains = @()
$result = [ordered]@{ passed = $false; signalSent = $false; exitCode = $null; forcedCleanup = $false }
try {
    if (-not $IsWindows -or (Test-Path -LiteralPath $ResultPath)) { throw 'Invalid console fixture' }
    Assert-Console @([uint]$PID)
    # The child must inherit enabled Ctrl+C; ignore it in this helper only afterward.
    if (-not [NativeCancelConsole]::SetConsoleCtrlHandler([IntPtr]::Zero, $false)) { throw 'Ctrl+C enable failed' }
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $Executable
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in ($ArgumentsJson | ConvertFrom-Json)) { $start.ArgumentList.Add($argument) }
    $child = [Diagnostics.Process]::Start($start)
    $child.StandardInput.Close()
    if (-not [NativeCancelConsole]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)) { throw 'Helper signal isolation failed' }
    # Discard bytes through bounded stream buffers; retain no transcript.
    $drains = @($child.StandardOutput.BaseStream.CopyToAsync([IO.Stream]::Null), $child.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null))
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path -LiteralPath $TriggerPath)) {
        if ($child.HasExited -or $clock.Elapsed.TotalSeconds -ge 180) { throw 'Native readiness deadline expired' }
        Start-Sleep -Milliseconds 25
    }
    Assert-Console @([uint]$PID, [uint]$child.Id)
    if (-not [NativeCancelConsole]::GenerateConsoleCtrlEvent(0, 0)) { throw 'Ctrl+C delivery failed' }
    $result.signalSent = $true
    if (-not $child.WaitForExit(20000)) { throw 'Native cancellation deadline expired' }
    foreach ($drain in $drains) { if (-not $drain.Wait(5000)) { throw 'Native output did not close' } }
    $result.exitCode = $child.ExitCode
    $result.passed = $child.ExitCode -ne 0
} catch {
    $result.failure = $_.Exception.GetType().Name
} finally {
    if ($child) {
        try {
            if (-not $child.HasExited) {
                $result.forcedCleanup = $true
                $result.passed = $false
                $child.Kill($true)
                if (-not $child.WaitForExit(5000)) { throw 'Owned client cleanup failed' }
            }
            foreach ($drain in $drains) { if (-not $drain.Wait(5000)) { throw 'Owned pipe cleanup failed' } }
        } catch { $result.passed = $false; $result.failure = $_.Exception.GetType().Name }
        $child.Dispose()
    }
}
$bytes = [Text.Encoding]::UTF8.GetBytes(($result | ConvertTo-Json -Compress))
$file = [IO.File]::Open($ResultPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
try { $file.Write($bytes) } finally { $file.Dispose() }
if (-not $result.passed) { exit 1 }
