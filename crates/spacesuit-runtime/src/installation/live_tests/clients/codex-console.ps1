# TC-ACC-BACKEND-KUBERNETES-001 K25/T005: actual native client readiness.
# Run in a fresh hidden Windows console, never in a captured tool PTY. The selected environment must already be ready,
# and Thread must be a retained, idle fixture task. One invocation is one sample.
# Reads terminal contents only in memory; emits no transcript, identity or paths.
[CmdletBinding(DefaultParameterSetName = 'Registered')]
param(
    [Parameter(Mandatory)][string]$Cli,
    [Parameter(Mandatory, ParameterSetName = 'Local')][string]$Project,
    [Parameter(Mandatory, ParameterSetName = 'Registered')][string]$RegisteredProject,
    [Parameter(Mandatory)][Guid]$Thread,
    [Parameter(Mandatory)][string]$ResultPath,
    [string]$Session,
    [string]$Prompt,
    [string]$CompletionPath,
    [string]$RpcReceiptPath,
    [string]$ProfilePath,
    [switch]$ContinuationOnly,
    [ValidateRange(5, 180)][int]$DeadlineSeconds = 60
)
$ErrorActionPreference = 'Stop'
$script:profileIncomplete = $false
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class CodexConsoleProbe {
  [StructLayout(LayoutKind.Sequential)] public struct Coord { public short X,Y; }
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public short Left,Top,Right,Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct Info { public Coord Size,Cursor; public ushort Attr; public Rect Window; public Coord Max; }
  [StructLayout(LayoutKind.Explicit, CharSet=CharSet.Unicode, Size=20)] public struct Input {
    [FieldOffset(0)] public ushort Type;
    [FieldOffset(4)] public int Down;
    [FieldOffset(8)] public ushort Repeat;
    [FieldOffset(10)] public ushort VirtualKey;
    [FieldOffset(12)] public ushort Scan;
    [FieldOffset(14)] public char Unicode;
    [FieldOffset(16)] public uint Flags;
  }
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern IntPtr CreateFileW(string name,uint access,uint share,IntPtr security,uint creation,uint flags,IntPtr template);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool GetConsoleScreenBufferInfo(IntPtr handle,out Info info);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern bool ReadConsoleOutputCharacterW(IntPtr handle,StringBuilder text,uint length,Coord coord,out uint read);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern bool WriteConsoleInputW(IntPtr handle,Input[] records,uint count,out uint written);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
}
'@

function Read-CodexConsole([IntPtr]$OutputHandle) {
    $info = [CodexConsoleProbe+Info]::new()
    if (-not [CodexConsoleProbe]::GetConsoleScreenBufferInfo($OutputHandle, [ref]$info)) { throw 'Console state unavailable' }
    # Include bounded scrollback because /status can be taller than the viewport.
    $top = [Math]::Max(0, [int]$info.Window.Top - 160)
    $width = [int]$info.Size.X
    $rows = [int]$info.Window.Bottom - $top + 1
    if ($width -lt 80 -or $width * $rows -gt 262144) { throw 'Unsupported terminal dimensions' }
    $coord = [CodexConsoleProbe+Coord]::new(); $coord.Y = $top
    $buffer = [Text.StringBuilder]::new($width * $rows)
    $read = [uint32]0
    if (-not [CodexConsoleProbe]::ReadConsoleOutputCharacterW($OutputHandle, $buffer, $width * $rows, $coord, [ref]$read)) { throw 'Console read failed' }
    $raw = $buffer.ToString()
    # A sampled marker rejects capture; absence does not prove every write succeeded.
    if ($ProfilePath -and ($raw.Contains('spacesuit-profile-unavailable') -or $raw.Contains('spacesuit-profile-truncated'))) { $script:profileIncomplete = $true }
    $lines = for ($row = 0; $row -lt $rows; $row++) { $raw.Substring($row * $width, $width).TrimEnd() }
    $cursorRow = [int]$info.Cursor.Y - $top
    $currentLine = if ($cursorRow -ge 0 -and $cursorRow -lt $rows) { $lines[$cursorRow] } else { '' }
    $text = $lines -join "`n"
    $pairingPrompt = 'Set up Codex Remote pairing when ready? [y/N] '
    [pscustomobject]@{
        Text = $text
        Viewport = $lines[([int]$info.Window.Top - $top)..([int]$info.Window.Bottom - $top)] -join "`n"
        Footer = $lines[([Math]::Max(0, $cursorRow - 3))..([Math]::Min($rows - 1, $cursorRow + 5))] -join "`n"
        Composer = $currentLine -match '^\s*›'
        ComposerLine = $currentLine
        PromptViewportCursorOffsets = @(
            ([int]$info.Window.Top - $top)..([int]$info.Window.Bottom - $top) |
                Where-Object { $Prompt -and $lines[$_].Contains($Prompt) } |
                ForEach-Object { $_ - $cursorRow }
        )
        PairingPrompt = $info.Cursor.Y -ge $info.Window.Top -and $info.Cursor.Y -le $info.Window.Bottom -and
            $info.Cursor.X -eq $pairingPrompt.Length -and $lines[$cursorRow] -ceq $pairingPrompt.TrimEnd()
        # Numeric diagnostics only: columns, buffer rows, viewport top/bottom, cursor x/y.
        Geometry = @([int]$info.Size.X, [int]$info.Size.Y, [int]$info.Window.Top, [int]$info.Window.Bottom, [int]$info.Cursor.X, [int]$info.Cursor.Y)
        NonEmpty = $raw.Trim().Length -ne 0
        ComposerRows = [Regex]::Matches($text, '(?m)^\s*›').Count
    }
}

function Assert-ContinuationNotAborted {
    if ($CompletionPath -and (Test-Path -LiteralPath $CompletionPath) -and [IO.File]::ReadAllText($CompletionPath) -ceq 'abort') { throw 'Client continuation aborted' }
}

function Write-CodexKeys([IntPtr]$InputHandle, [string]$Text) {
    $records = [Collections.Generic.List[CodexConsoleProbe+Input]]::new()
    foreach ($character in $Text.ToCharArray()) {
        $key = [CodexConsoleProbe+Input]::new()
        $key.Type = 1; $key.Down = 1; $key.Repeat = 1; $key.Unicode = $character
        if ($character -eq "`r") { $key.VirtualKey = 13 }
        $records.Add($key)
        $key.Down = 0; $records.Add($key)
    }
    $written = [uint32]0
    Assert-ContinuationNotAborted
    if (-not [CodexConsoleProbe]::WriteConsoleInputW($InputHandle, $records.ToArray(), $records.Count, [ref]$written) -or $written -ne $records.Count) { throw 'Console input failed' }
}

function Get-ConsoleFailureClass([string]$Text) {
    # Exact Spacesuit diagnostics from HostControlError and RemoteTunnel.
    # These identify the reported failure, not the underlying disconnect cause.
    $messages = [ordered]@{
        'process-exit-error' = @('OPS_BACKEND_FAILURE: the environment process exited unsuccessfully')
        'native-start-error' = @('CDX_TRANSPORT_LOST: native Codex Remote client failed to run')
        'tunnel-error' = @(
            'CDX_TRANSPORT_LOST: the app-server Remote target is not verified'
            'CDX_TRANSPORT_LOST: host-loopback Remote bind failed'
            'CDX_TRANSPORT_LOST: Remote tunnel worker could not start'
            'CDX_TRANSPORT_LOST: Remote tunnel health is unavailable'
            'CDX_TRANSPORT_LOST: app-server proxy provider is unavailable'
            'CDX_TRANSPORT_LOST: Remote tunnel client worker could not start'
            'CDX_TRANSPORT_LOST: Remote tunnel accept failed'
        )
    }
    $seen = @($messages.Keys | Where-Object {
        $messages[$_] | Where-Object { $Text.Contains($_) } | Select-Object -First 1
    })
    if ($seen.Count -eq 1) { return $seen[0] }
    if ($seen.Count -gt 1) { return 'multiple' }
    return 'unclassified'
}

function Send-CodexCommand($Child, $Clock, [IntPtr]$InputHandle, [IntPtr]$OutputHandle, [string]$Command, [int]$TimeoutSeconds) {
    # Upstream 0.162.1 buffers rapid Char events as paste. Enter before that
    # buffer reaches the textarea becomes a newline, not a slash command.
    # Observe its exact visible echo before sending Enter, once per command.
    # See tui/src/bottom_pane/chat_composer/{reconnect,paste_input}.rs.
    Write-CodexKeys $InputHandle $Command
    $echo = '^\s*›\s*' + [Regex]::Escape($Command) + '\s*$'
    while ($Clock.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        Assert-ContinuationNotAborted
        if ($Child.HasExited) { throw 'Client exited before command submission' }
        $screen = Read-CodexConsole $OutputHandle
        if ($screen.Composer -and $screen.ComposerLine -cmatch $echo) {
            Write-CodexKeys $InputHandle "`r"
            return
        }
        Start-Sleep -Milliseconds 10
    }
    throw 'Client command deadline expired'
}

function Wait-CodexReady($Child, $Clock, [IntPtr]$InputHandle, [IntPtr]$OutputHandle, [Guid]$ExpectedThread, [string]$ExpectedDirectory, [int]$TimeoutSeconds, [Collections.IDictionary]$Progress) {
    # Codex 0.162.1 renders an editable provisional composer before configuration.
    # /status adds its card immediately, before its asynchronous rate-limit refresh:
    # upstream tui/src/chatwidget/{slash_dispatch,status_controls}.rs.
    # A different Directory or Session field ends this card; never pair cards.
    $status = '(?m)^.*\bDirectory:\s+' + [Regex]::Escape($ExpectedDirectory) + '\s*[│┃║]?\s*$\n(?:(?![^\n]*\b(?:Directory|Session):)[^\n]*\n){0,16}[^\n]*\bSession:\s+' + [Regex]::Escape($ExpectedThread.ToString()) + '\b'
    # Upstream can put these mode indicators at the right of the UUID's row:
    # bottom_pane/{chat_composer,footer,textarea}.rs. No arbitrary suffix is valid.
    $mode = 'Plan mode(?: \(shift\+tab to cycle\))?(?: · IDE context)?|IDE context'
    $right = '(?:Vim: (?:Insert|Normal)(?: \| (?:' + $mode + '))?|' + $mode + ')'
    $identity = '(?m)^[ \t]*' + [Regex]::Escape($ExpectedThread.ToString()) + '(?:[ \t]+' + $right + ')?[ \t]*$'
    $waiting = 'Resuming session…|Forking session…|Booting MCP server:|Starting MCP servers|Reconnecting to server…'
    $knownError = 'Reconnect failed — check the endpoint, then relaunch|MCP startup incomplete'
    $sent = $false
    $before = 0
    while ($Clock.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        Assert-ContinuationNotAborted
        if ($Child.HasExited) { throw 'Client exited before readiness' }
        $screen = Read-CodexConsole $OutputHandle
        $Progress['consoleReads'] = [int]$Progress['consoleReads'] + 1
        if ($screen.NonEmpty) { $Progress['nonEmptyReads'] = [int]$Progress['nonEmptyReads'] + 1 }
        $Progress['consoleGeometry'] = $screen.Geometry
        $Progress['composerRowsMax'] = [Math]::Max([int]$Progress['composerRowsMax'], $screen.ComposerRows)
        $Progress['footerNonEmptySeen'] = $Progress['footerNonEmptySeen'] -or $screen.Footer.Trim().Length -ne 0
        $Progress['composerSeen'] = $Progress['composerSeen'] -or $screen.Composer
        $footerMatches = $screen.Footer -cmatch $identity
        if ($footerMatches -and $null -eq $Progress['configuredThreadMs']) {
            $Progress['configuredThreadMs'] = [Math]::Round($Clock.Elapsed.TotalMilliseconds, 3)
        }
        $Progress['configuredThreadSeen'] = $Progress['configuredThreadSeen'] -or $footerMatches
        $Progress['expectedThreadAnywhere'] = $Progress['expectedThreadAnywhere'] -or $screen.Text.Contains($ExpectedThread.ToString())
        $Progress['footerFormatMismatch'] = $Progress['footerFormatMismatch'] -or ($screen.Footer.Contains($ExpectedThread.ToString()) -and -not $footerMatches)
        $Progress['waitingStateSeen'] = $Progress['waitingStateSeen'] -or $screen.Viewport -cmatch $waiting
        $Progress['knownErrorSeen'] = $Progress['knownErrorSeen'] -or $screen.Viewport -cmatch $knownError
        $Progress['trustPromptSeen'] = $Progress['trustPromptSeen'] -or ($screen.Viewport.Contains('Do you trust the contents of this directory?') -and
            $screen.Viewport.Contains('Yes, continue') -and $screen.Viewport.Contains('No, quit'))
        $Progress['updatePromptSeen'] = $Progress['updatePromptSeen'] -or ($screen.Viewport.Contains('Update available!') -and
            $screen.Viewport.Contains('Update now (runs `') -and $screen.Viewport.Contains('Skip until next version'))
        if ($screen.PairingPrompt) {
            $Progress['pairingPromptSeen'] = $true
            # remote.rs prints this exact current-line prompt before starting Codex.
            # Decline its optional setup once; never answer historical terminal text.
            if (-not $Progress['pairingDeclined'] -and -not $Progress['configuredThreadSeen'] -and -not $sent) {
                Write-CodexKeys $InputHandle "N`r"
                $Progress['pairingDeclined'] = $true
            }
        }
        $settled = $screen.Composer -and $screen.Footer -cnotmatch $waiting -and $screen.Footer -cnotmatch $knownError
        # Keep only predicates, never the rendered card or its private fields.
        $Progress['directoryFieldSeen'] = $Progress['directoryFieldSeen'] -or $screen.Text -cmatch '\bDirectory:'
        $Progress['expectedDirectorySeen'] = $Progress['expectedDirectorySeen'] -or $screen.Text.Contains($ExpectedDirectory)
        $Progress['expectedDirectoryFieldSeen'] = $Progress['expectedDirectoryFieldSeen'] -or $screen.Text -cmatch ('(?m)\bDirectory:\s+' + [Regex]::Escape($ExpectedDirectory) + '\s*[│┃║]?\s*$')
        $Progress['sessionFieldSeen'] = $Progress['sessionFieldSeen'] -or $screen.Text -cmatch '\bSession:'
        $Progress['expectedSessionFieldSeen'] = $Progress['expectedSessionFieldSeen'] -or $screen.Text -cmatch ('\bSession:\s+' + [Regex]::Escape($ExpectedThread.ToString()) + '\b')
        $Progress['footerIdentityCurrent'] = $footerMatches
        $Progress['composerCurrent'] = $screen.Composer
        $Progress['footerWaitingCurrent'] = $screen.Footer -cmatch $waiting
        $Progress['footerErrorCurrent'] = $screen.Footer -cmatch $knownError
        # Useful-work qualification verifies the resulting exact-thread edit
        # independently. K25 retains its fresh status-card boundary below.
        if ($ContinuationOnly -and $settled -and $footerMatches) {
            return [Math]::Round($Clock.Elapsed.TotalMilliseconds, 3)
        }
        if ($sent) {
            $Progress['settledAfterStatus'] = $Progress['settledAfterStatus'] -or $settled
            $Progress['freshStatusCardSeen'] = $Progress['freshStatusCardSeen'] -or [Regex]::Matches($screen.Text, $status).Count -gt $before
        }
        if (-not $sent -and $settled -and $footerMatches) {
            $before = [Regex]::Matches($screen.Text, $status).Count
            Send-CodexCommand $Child $Clock $InputHandle $OutputHandle '/status' $TimeoutSeconds
            $Progress['statusSubmittedMs'] = [Math]::Round($Clock.Elapsed.TotalMilliseconds, 3)
            $Progress['statusCommandEchoed'] = $true
            $sent = $true
            $Progress['statusRequested'] = $true
        } elseif ($sent -and $settled -and [Regex]::Matches($screen.Text, $status).Count -gt $before) {
            # The configured footer gates initial input. This fresh card then
            # proves the exact workspace and thread independently of footer
            # presentation, with the current editable composer still required.
            return [Math]::Round($Clock.Elapsed.TotalMilliseconds, 3)
        }
        Start-Sleep -Milliseconds 10
    }
    throw 'Client readiness deadline expired'
}

$child = $null
$inputHandle = [IntPtr]::Zero
$outputHandle = [IntPtr]::Zero
$result = [ordered]@{ client = 'codex'; passed = $false; stage = 'prepare'; readyMs = $null; pollMs = 10; composerSeen = $false; configuredThreadSeen = $false; statusRequested = $false
    configuredThreadMs = $null; statusSubmittedMs = $null
    spacesuitExitCode = $null; spacesuitExitMs = $null; finalConsoleRead = $false; finalConsoleFailureClass = 'unclassified'
    statusCommandEchoed = $false; promptSubmitted = $false; completionObserved = $false
    directoryFieldSeen = $false; expectedDirectorySeen = $false; expectedDirectoryFieldSeen = $false; sessionFieldSeen = $false; expectedSessionFieldSeen = $false
    footerIdentityCurrent = $false; composerCurrent = $false; footerWaitingCurrent = $false; footerErrorCurrent = $false; settledAfterStatus = $false; freshStatusCardSeen = $false
    pairingPromptSeen = $false; pairingDeclined = $false; footerNonEmptySeen = $false; consoleReads = 0; nonEmptyReads = 0; composerRowsMax = 0; consoleGeometry = $null; failureCode = $null
    expectedThreadAnywhere = $false; footerFormatMismatch = $false; waitingStateSeen = $false; knownErrorSeen = $false; trustPromptSeen = $false; updatePromptSeen = $false }
try {
    Assert-ContinuationNotAborted
    if (-not $IsWindows -or [Console]::IsInputRedirected -or [Console]::IsOutputRedirected) { throw 'A dedicated Windows console is required' }
    if ($ContinuationOnly -and (-not $Prompt -or $ProfilePath)) { throw 'Continuation requires useful work and cannot measure readiness' }
    if (Test-Path -LiteralPath $ResultPath) { throw 'Result path already exists' }
    $cliPath = (Get-Item -LiteralPath $Cli).FullName
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $cliPath
    $start.UseShellExecute = $false
    if ($RpcReceiptPath) { $start.Environment['SPACESUIT_TEST_NATIVE_RPC_RECEIPT'] = $RpcReceiptPath }
    if ($ProfilePath) {
        if (Test-Path -LiteralPath $ProfilePath) { throw 'Profile result already exists' }
        $start.Environment['SPACESUIT_PROFILE'] = '1'
        $start.Environment['SPACESUIT_PROFILE_FILE'] = $ProfilePath
    }
    $start.CreateNoWindow = $false # Inherit the hidden host; never request another console.
    $start.WorkingDirectory = (Get-Location).ProviderPath
    $arguments = @('launch', '--connect')
    if ($PSCmdlet.ParameterSetName -eq 'Local') {
        $projectPath = (Get-Item -LiteralPath $Project).FullName
        $start.WorkingDirectory = $projectPath
        $arguments += @('--project', $projectPath)
    } else { $arguments += @('--registered-project', $RegisteredProject) }
    if ($Session) { $arguments += @('--session', $Session) }
    # Invocation-only display field: upstream omits it until the thread starts.
    # It exposes initialization even when resumed history hides the model header.
    $arguments += @('--', 'resume', $Thread.ToString(), '--no-alt-screen', '-c', 'tui.status_line=["thread-id"]', '-c', 'check_for_update_on_startup=false')
    foreach ($argument in $arguments) { $start.ArgumentList.Add($argument) }
    # The existing Windows/Linux transport maps /workspace to this host alias.
    # Match upstream status/helpers.rs home abbreviation; keep the fixture path
    # short enough to display without truncation. Verify remote pwd separately.
    $expectedDirectory = $start.WorkingDirectory
    $homeDirectory = [Environment]::GetFolderPath('UserProfile').TrimEnd('\')
    if ($expectedDirectory.Equals($homeDirectory, [StringComparison]::Ordinal)) { $expectedDirectory = '~' }
    elseif ($expectedDirectory.StartsWith($homeDirectory + '\', [StringComparison]::Ordinal)) { $expectedDirectory = '~' + $expectedDirectory.Substring($homeDirectory.Length) }
    $outputHandle = [CodexConsoleProbe]::CreateFileW('CONOUT$', 2147483648, 3, [IntPtr]::Zero, 3, 0, [IntPtr]::Zero)
    $inputHandle = [CodexConsoleProbe]::CreateFileW('CONIN$', 3221225472, 3, [IntPtr]::Zero, 3, 0, [IntPtr]::Zero)
    if ($outputHandle -eq [IntPtr](-1) -or $inputHandle -eq [IntPtr](-1)) { throw 'Console access unavailable' }
    $result.stage = 'attach'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Assert-ContinuationNotAborted
    if ($ProfilePath) {
        $result.startBeforeMs = $clock.Elapsed.TotalMilliseconds
        $result.startUtcMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $result.startAfterMs = $clock.Elapsed.TotalMilliseconds
    }
    $child = [Diagnostics.Process]::Start($start)
    if ($ProfilePath) { $result.spacesuitProcessId = $child.Id }
    $result.readyMs = Wait-CodexReady $child $clock $inputHandle $outputHandle $Thread $expectedDirectory $DeadlineSeconds $result
    if ($ProfilePath) {
        $result.readyBeforeMs = $clock.Elapsed.TotalMilliseconds
        $result.readyUtcMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $result.readyAfterMs = $clock.Elapsed.TotalMilliseconds
    }
    if ($Prompt) {
        $result.stage = 'continue'
        Send-CodexCommand $child $clock $inputHandle $outputHandle $Prompt ($DeadlineSeconds + 10)
        $result.promptSubmitted = $true
        while ($clock.Elapsed.TotalSeconds -lt 300) {
            if ($child.HasExited) { throw 'Client exited before completion' }
            # The observer verifies completed history and independent workspace
            # checks before releasing this client. Partial publication is pending.
            $completion = if (Test-Path -LiteralPath $CompletionPath) { [IO.File]::ReadAllText($CompletionPath) } else { '' }
            if ($completion -ceq 'complete') { $result.completionObserved = $true; break }
            if ($completion -ceq 'abort') { throw 'Client continuation aborted' }
            Start-Sleep -Milliseconds 100
        }
        if (-not $result.completionObserved) { throw 'Client completion deadline expired' }
    }
    $result.passed = $true
    $result.stage = 'complete'
} catch {
    # Do not echo exceptions containing paths, client output or configuration.
    $result.failure = $_.Exception.GetType().Name
    $codes = @{
        'Console state unavailable' = 'console-state'; 'Unsupported terminal dimensions' = 'console-dimensions'
        'Console read failed' = 'console-read'; 'Console input failed' = 'console-input'
        'Client exited before readiness' = 'client-exited'; 'Client readiness deadline expired' = 'readiness-deadline'
        'Client exited before command submission' = 'client-exited'; 'Client command deadline expired' = 'command-deadline'
        'A dedicated Windows console is required' = 'console-required'; 'Console access unavailable' = 'console-open'
        'Result path already exists' = 'result-exists'
        'Client exited before completion' = 'client-exited'; 'Client continuation aborted' = 'continuation-aborted'
        'Client completion deadline expired' = 'completion-deadline'
    }
    $result.failureCode = $codes[$_.Exception.Message]
    if (-not $result.failureCode) { $result.failureCode = 'unexpected' }
} finally {
    if ($child -and $child.HasExited) {
        # Sample natural exit before any owned-process termination is attempted.
        $result.spacesuitExitCode = $child.ExitCode
        $result.spacesuitExitMs = [Math]::Round($clock.Elapsed.TotalMilliseconds, 3)
    }
    if ($child) {
        try {
            $screen = Read-CodexConsole $outputHandle
            $result.finalConsoleRead = $true
            $result.consoleGeometry = $screen.Geometry
            $result.finalPromptViewportCursorOffsets = $screen.PromptViewportCursorOffsets
            $result.finalConsoleFailureClass = Get-ConsoleFailureClass $screen.Text
            # Fixed upstream text presence only; neither history nor previews prove receipt.
            $result.finalNativeTurnStartErrorTextVisible = $screen.Viewport.Contains('Failed to start turn:')
            $result.finalUnavailableThreadTextVisible = $screen.Viewport -cmatch 'This\s+conversation\s+is\s+unavailable\.\s+Its\s+cached\s+transcript\s+and\s+draft\s+remain\s+here;\s+input\s+is\s+paused\.|This\s+conversation\s+is\s+read-only\s+or\s+unavailable;\s+no\s+operation\s+was\s+sent\.'
            if ($result.promptSubmitted) {
                $promptPattern = [Regex]::Escape($Prompt)
                $result.finalQueuedFollowupPromptVisible = $screen.Viewport -cmatch ('(?m)^[ \t]*• Queued follow-up inputs[ \t]*\n[ \t]*↳[ \t]+' + $promptPattern + '[ \t]*$')
                $result.finalAfterToolPromptVisible = $screen.Viewport -cmatch ('(?m)^[ \t]*• Messages to be submitted after next tool call(?: \(press [^\r\n]+ to interrupt and send immediately\))?[ \t]*\n[ \t]*↳[ \t]+' + $promptPattern + '[ \t]*$')
                $result.finalAfterTurnPromptVisible = $screen.Viewport -cmatch ('(?m)^[ \t]*• Messages to be submitted at end of turn[ \t]*\n[ \t]*↳[ \t]+' + $promptPattern + '[ \t]*$')
            }
        } catch {
            # Diagnostics must not replace the original failure or prevent cleanup.
        }
    }
    if ($child -and -not $child.HasExited) {
        try {
            $child.Kill($true) # Only the process subtree created by this invocation.
            if (-not $child.WaitForExit(5000)) { throw 'Owned client cleanup timed out' }
        } catch {
            if (-not $child.HasExited) {
                $result.passed = $false; $result.stage = 'cleanup'
                $result.remainingProcessId = $child.Id
                $result.failureCode = 'cleanup-failed'
            }
        }
    }
    if ($child) { $child.Dispose() }
    foreach ($handle in @($inputHandle, $outputHandle)) {
        if ($handle -ne [IntPtr]::Zero -and $handle -ne [IntPtr](-1)) { [CodexConsoleProbe]::CloseHandle($handle) | Out-Null }
    }
}
$result.profileIncomplete = $script:profileIncomplete
$json = [Text.Encoding]::UTF8.GetBytes(($result | ConvertTo-Json -Compress))
$file = [IO.File]::Open($ResultPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
try { $file.Write($json) } finally { $file.Dispose() }
if (-not $result.passed) { exit 1 }
