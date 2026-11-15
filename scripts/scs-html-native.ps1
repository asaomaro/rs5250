# Native SCS HTML verification in Windows PowerShell 5.1. No Node or build step.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateNotNullOrEmpty()][string]$BinaryRoot,
    [string]$FixtureBinary = ''
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$script:Stage = 'preflight'
$script:FailureCode = 'unexpected_failure'

# Reuse the committed smoke's ownership/quoting/pipe/exit rules without executing its main.
$helperSource = Join-Path $PSScriptRoot 'windows-smoke.ps1'
$helperTokens = $null
$helperErrors = $null
$helperAst = [Management.Automation.Language.Parser]::ParseFile($helperSource, [ref]$helperTokens, [ref]$helperErrors)
if ($helperErrors.Count -ne 0) { throw 'shared_helper_parser_failed' }
$helperNames = @('Assert-Check', 'Read-Property', 'Assert-OwnedUri', 'Quote-NativeArgument', 'Pump-Events', 'Wait-Event', 'Assert-ListenerClosed', 'Wait-OwnedExit', 'Close-OwnedWindow', 'Dispose-OwnedProcess')
$foundHelpers = @{}
foreach ($definition in $helperAst.FindAll({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst]}, $true)) {
    if ($definition.Name -in $helperNames) {
        . ([ScriptBlock]::Create($definition.Extent.Text))
        $foundHelpers[$definition.Name] = $true
    }
}
foreach ($name in $helperNames) {
    if (-not $foundHelpers.ContainsKey($name)) { throw 'shared_helper_missing' }
}

# Validate the complete JSON schema and return immutable tuples for both execution and injection.
function Convert-SCSManifest([string]$Text) {
    Assert-Check ($Text.Length -le 65536) 'manifest_size'
    # ASCII schema needs no JSON escapes; rejecting them makes duplicate-key counts unambiguous.
    Assert-Check (-not $Text.Contains('\')) 'manifest_escape'
    $value = ConvertFrom-Json -InputObject $Text
    Assert-Check ($value -is [PSCustomObject]) 'manifest_shape'
    Assert-Check ((@($value.PSObject.Properties.Name | Sort-Object) -join ',') -ceq 'cases,version') 'manifest_shape'
    $version = Read-Property $value 'version'
    Assert-Check (($version -is [int] -or $version -is [long]) -and $version -eq 1) 'manifest_shape'
    $cases = Read-Property $value 'cases'
    Assert-Check ($cases -is [Array] -and $cases.Count -ge 1 -and $cases.Count -le 32) 'manifest_cases'
    $entries = [Collections.Generic.List[object]]::new()
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($case in $cases) {
        Assert-Check ($case -is [PSCustomObject]) 'manifest_case'
        Assert-Check ((@($case.PSObject.Properties.Name | Sort-Object) -join ',') -ceq 'expectedSteps,name') 'manifest_case'
        $name = Read-Property $case 'name'
        $steps = Read-Property $case 'expectedSteps'
        Assert-Check ($name -is [string] -and $name -cmatch '^[a-z][a-z0-9-]{0,31}$' -and $names.Add($name)) 'manifest_name'
        Assert-Check (($steps -is [int] -or $steps -is [long]) -and $steps -ge 1 -and $steps -le 512) 'manifest_steps'
        $entries.Add([Tuple]::Create([string]$name, [int]$steps))
    }
    foreach ($key in @('version', 'cases', 'name', 'expectedSteps')) {
        $expected = if ($key -in @('version', 'cases')) { 1 } else { $cases.Count }
        Assert-Check ([regex]::Matches($Text, ('"' + $key + '"\s*:')).Count -eq $expected) 'manifest_duplicate_key'
    }
    return ,([Array]::AsReadOnly([object[]]$entries.ToArray()))
}

# Reject incomplete, repeated, reordered, or shortened results before emitting success.
function Assert-SCSResults($Cases, $Results) {
    Assert-Check ($Results -is [Array] -and $Results.Count -eq $Cases.Count) 'case_coverage'
    for ($index = 0; $index -lt $Cases.Count; $index++) {
        $result = $Results[$index]
        $ok = Read-Property $result 'ok'
        $kind = Read-Property $result 'kind'
        $steps = Read-Property $result 'steps'
        $fonts = Read-Property $result 'fontCandidates'
        Assert-Check ($ok -is [bool] -and $ok -and $kind -is [string] -and $kind -ceq $Cases[$index].Item1 -and ($steps -is [int] -or $steps -is [long]) -and $steps -eq $Cases[$index].Item2 -and ($fonts -is [int] -or $fonts -is [long]) -and $fonts -eq 7) 'case_coverage'
    }
}

function Set-SCSChildEnvironment($StartInfo, [string]$Profile, [int]$DebugPort) {
    # T5's four credential/tool prefixes are retained; SCS additionally owns all WebView2 overrides.
    foreach ($name in @($StartInfo.EnvironmentVariables.Keys)) {
        if ($name -match '^(AS400_|PUB400_|NODE_|ELECTRON_)' -or $name -match 'SECRET' -or $name -match '^WEBVIEW2_') {
            $StartInfo.EnvironmentVariables.Remove($name)
        }
    }
    $emptyPath = Join-Path ([IO.Path]::GetTempPath()) ('ts5250-no-node-' + [Guid]::NewGuid().ToString('N'))
    Assert-Check (-not [IO.File]::Exists($emptyPath) -and -not [IO.Directory]::Exists($emptyPath)) 'path_isolation_failed'
    $StartInfo.EnvironmentVariables['PATH'] = $emptyPath
    if ($Profile -ne '') {
        Assert-Check ($DebugPort -gt 0 -and $DebugPort -le 65535 -and [IO.Path]::IsPathRooted($Profile)) 'invalid_debug_configuration'
        $StartInfo.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = $Profile
        $StartInfo.EnvironmentVariables['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = '--remote-debugging-port=' + $DebugPort + ' --remote-debugging-address=127.0.0.1'
    } else {
        Assert-Check ($DebugPort -eq 0) 'invalid_debug_configuration'
    }
}

function Start-SCSProcess([string]$Executable, [string[]]$Arguments, [string]$Profile = '', [int]$DebugPort = 0) {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $Executable
    $start.WorkingDirectory = $BinaryRoot
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [Text.UTF8Encoding]::new($false)
    $start.StandardErrorEncoding = [Text.UTF8Encoding]::new($false)
    $start.Arguments = (($Arguments | ForEach-Object { Quote-NativeArgument $_ }) -join ' ')
    Set-SCSChildEnvironment $start $Profile $DebugPort
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    $started = $false
    try {
        $started = $process.Start()
        Assert-Check $started 'process_start_failed'
        return [PSCustomObject]@{
            Process = $process; Started = $true
            Reads = @{Out = $process.StandardOutput.ReadLineAsync(); Err = $process.StandardError.ReadLineAsync()}
            Records = [Collections.Generic.List[object]]::new()
        }
    } catch {
        # The owner exists before reader initialization. Never query an unstarted Process.
        if ($started) {
            try { if (-not $process.HasExited) { $process.Kill(); [void]$process.WaitForExit(5000) } } catch { }
        }
        $process.Dispose()
        throw
    }
}

function Complete-SCSProcess($Child) {
    if ($null -eq $Child) { return }
    if (-not $Child.Started) { $Child.Process.Dispose(); return }
    try {
        if (-not $Child.Process.HasExited) {
            $Child.Process.Kill()
            Assert-Check ($Child.Process.WaitForExit(5000)) 'owned_process_cleanup_timeout'
        }
    } finally { Dispose-OwnedProcess $Child }
}

function New-SCSOwnedTemp {
    $path = Join-Path ([IO.Path]::GetTempPath()) ('ts5250-scs-native-' + [Guid]::NewGuid().ToString('N'))
    Assert-Check (-not [IO.Directory]::Exists($path) -and -not [IO.File]::Exists($path)) 'temp_root_already_exists'
    [void][IO.Directory]::CreateDirectory($path)
    return $path
}

function Remove-SCSOwnedTemp([string]$Path) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 8) {
        if (-not [IO.Directory]::Exists($Path)) { return }
        Assert-Check (([IO.File]::GetAttributes($Path) -band [IO.FileAttributes]::ReparsePoint) -eq 0) 'owned_temp_replaced'
        try { [IO.Directory]::Delete($Path, $true); return } catch [IO.IOException] { } catch [UnauthorizedAccessException] { }
        Start-Sleep -Milliseconds 100
    }
    Assert-Check $false 'owned_temp_cleanup_timeout'
}

function Get-CDPCandidatePort {
    # WebView2 takes an explicit debug port. Readiness is established later by the owned page URL.
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    try { $listener.Start(); return [int]$listener.LocalEndpoint.Port } finally { $listener.Stop() }
}

function Assert-CDPEndpoint($Text, [int]$Port) {
    Assert-Check ($Text -is [string]) 'invalid_cdp_endpoint'
    Assert-Check ($Text -cmatch '^ws://127\.0\.0\.1:[0-9]{1,5}/devtools/page/[A-Za-z0-9_.-]{1,128}$') 'invalid_cdp_endpoint'
    $uri = [Uri]::new($Text, [UriKind]::Absolute)
    Assert-Check ($uri.Port -eq $Port -and $Port -gt 0 -and $Port -le 65535 -and $uri.UserInfo -eq '') 'invalid_cdp_endpoint'
    return $uri
}

function Select-SCSCDPTarget($Targets, [string]$OwnedUrl, [int]$Port) {
    [void](Assert-OwnedUri $OwnedUrl)
    Assert-Check ($Targets -is [Array]) 'invalid_cdp_target_container'
    $selected = $null
    foreach ($candidate in $Targets) {
        Assert-Check ($candidate -is [PSCustomObject]) 'invalid_cdp_target'
        $type = Read-Property $candidate 'type'
        $url = Read-Property $candidate 'url'
        Assert-Check ($type -is [string] -and $url -is [string]) 'invalid_cdp_target'
        if ($type -ceq 'page' -and $url -ceq $OwnedUrl) {
            Assert-Check ($null -eq $selected) 'ambiguous_cdp_target'
            $socketUrl = Read-Property $candidate 'webSocketDebuggerUrl'
            $endpoint = Assert-CDPEndpoint $socketUrl $Port
            $selected = [PSCustomObject]@{Endpoint = $endpoint; PageUrl = $url}
        }
    }
    return $selected
}

function Convert-SCSCDPTargetList([string]$Text) {
    $trimmed = $Text.Trim()
    Assert-Check ($trimmed.StartsWith('[') -and $trimmed.EndsWith(']')) 'invalid_cdp_target_container'
    try {
        # Validate the complete document first. The wrapper preserves empty/singleton root arrays in PS5.
        [void](ConvertFrom-Json -InputObject $trimmed)
        $wrapped = ConvertFrom-Json -InputObject ('{"items":' + $trimmed + '}')
    } catch { Assert-Check $false 'invalid_cdp_target_json' }
    return ,(Read-Property $wrapped 'items')
}

function Read-SCSCDPTargets([int]$Port) {
    $base = 'http://127.0.0.1:' + $Port + '/'
    [void](Assert-OwnedUri $base)
    $request = [Net.HttpWebRequest]::Create($base + 'json/list')
    $request.Proxy = $null
    $request.AllowAutoRedirect = $false
    $request.KeepAlive = $false
    $request.Timeout = 1000
    $request.ReadWriteTimeout = 1000
    $response = $null
    $stream = $null
    $memory = [IO.MemoryStream]::new()
    try {
        $response = $request.GetResponse()
        Assert-Check ([int]$response.StatusCode -eq 200 -and $response.ContentType.StartsWith('application/json')) 'invalid_cdp_http_response'
        $stream = $response.GetResponseStream()
        $buffer = New-Object byte[] 8192
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            Assert-Check ($clock.Elapsed.TotalSeconds -lt 2) 'cdp_discovery_timeout'
            $count = $stream.Read($buffer, 0, $buffer.Length)
            if ($count -eq 0) { break }
            Assert-Check ($memory.Length + $count -le 1048576) 'cdp_response_limit'
            $memory.Write($buffer, 0, $count)
        }
        $text = [Text.UTF8Encoding]::new($false, $true).GetString($memory.ToArray())
        return ,(Convert-SCSCDPTargetList $text)
    } finally {
        if ($null -ne $stream) { $stream.Dispose() }
        if ($null -ne $response) { $response.Dispose() }
        $memory.Dispose()
    }
}

function Test-SCSCDPNotReady($Failure) {
    $exception = $Failure.Exception
    while ($null -ne $exception) {
        if ($exception -is [Net.WebException]) {
            return $exception.Status -in @([Net.WebExceptionStatus]::ConnectFailure, [Net.WebExceptionStatus]::Timeout, [Net.WebExceptionStatus]::ConnectionClosed, [Net.WebExceptionStatus]::ReceiveFailure, [Net.WebExceptionStatus]::KeepAliveFailure)
        }
        $exception = $exception.InnerException
    }
    return $false
}

function Wait-SCSCDPTarget($Child, [string]$OwnedUrl, [int]$Port) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 30) {
        Assert-Check (-not $Child.Process.HasExited) 'process_exited_before_cdp'
        Pump-Events $Child
        $targets = $null
        try { $targets = Read-SCSCDPTargets $Port } catch { if (-not (Test-SCSCDPNotReady $_)) { throw } }
        if ($null -ne $targets) {
            $target = Select-SCSCDPTarget $targets $OwnedUrl $Port
            if ($null -ne $target) { return $target }
        }
        Start-Sleep -Milliseconds 100
    }
    Assert-Check $false 'owned_cdp_target_timeout'
}

function Wait-SCSAsync($Task, [Diagnostics.Stopwatch]$Clock, [int]$TimeoutMs, [string]$Code) {
    $remaining = $TimeoutMs - [int]$Clock.ElapsedMilliseconds
    Assert-Check ($remaining -gt 0) $Code
    try { $completed = $Task.Wait($remaining) } catch { Assert-Check $false $Code }
    Assert-Check $completed $Code
    try { return ,$Task.GetAwaiter().GetResult() } catch { Assert-Check $false $Code }
}

function Read-SCSCDPMessage($Socket, [Threading.CancellationToken]$Token, [Diagnostics.Stopwatch]$Clock, [int]$TimeoutMs) {
    $memory = [IO.MemoryStream]::new()
    try {
        do {
            $buffer = New-Object byte[] 65536
            $part = Wait-SCSAsync ($Socket.ReceiveAsync([ArraySegment[byte]]::new($buffer), $Token)) $Clock $TimeoutMs 'cdp_receive_timeout'
            Assert-Check ($part.MessageType -eq [Net.WebSockets.WebSocketMessageType]::Text) 'invalid_cdp_message_type'
            Assert-Check ($part.Count -ge 0 -and $part.Count -le $buffer.Length -and $memory.Length + $part.Count -le 1048576) 'cdp_response_limit'
            $memory.Write($buffer, 0, $part.Count)
        } while (-not $part.EndOfMessage)
        try {
            $text = [Text.UTF8Encoding]::new($false, $true).GetString($memory.ToArray())
            $value = ConvertFrom-Json -InputObject $text
        } catch { Assert-Check $false 'invalid_cdp_json' }
        Assert-Check ($value -is [PSCustomObject]) 'invalid_cdp_message_container'
        return $value
    } finally { $memory.Dispose() }
}

function Read-SCSCDPReply($Message, [int]$ExpectedId) {
    Assert-Check ($Message -is [PSCustomObject]) 'invalid_cdp_message_container'
    $idProperty = $Message.PSObject.Properties['id']
    if ($null -eq $idProperty) {
        $method = Read-Property $Message 'method'
        Assert-Check ($method -is [string] -and $method -ne '') 'invalid_cdp_event'
        $parameters = $Message.PSObject.Properties['params']
        if ($null -ne $parameters) { Assert-Check ($parameters.Value -is [PSCustomObject]) 'invalid_cdp_event' }
        return [PSCustomObject]@{Matched = $false; Value = $null}
    }
    $id = $idProperty.Value
    Assert-Check (($id -is [int] -or $id -is [long]) -and $id -gt 0) 'invalid_cdp_id'
    if ($id -ne $ExpectedId) { return [PSCustomObject]@{Matched = $false; Value = $null} }
    Assert-Check ($null -eq (Read-Property $Message 'error')) 'cdp_protocol_error'
    $result = Read-Property $Message 'result'
    Assert-Check ($result -is [PSCustomObject]) 'invalid_cdp_result'
    return [PSCustomObject]@{Matched = $true; Value = $result}
}

function Invoke-SCSCDP($Connection, [string]$Method, [hashtable]$Parameters, [int]$TimeoutMs = 5000) {
    Assert-Check (-not $Connection.Child.Process.HasExited) 'owned_process_exited'
    Assert-Check ($TimeoutMs -gt 0 -and $TimeoutMs -le 30000) 'invalid_cdp_timeout'
    $Connection.NextId++
    $id = $Connection.NextId
    $bytes = [Text.Encoding]::UTF8.GetBytes((@{id = $id; method = $Method; params = $Parameters} | ConvertTo-Json -Depth 20 -Compress))
    Assert-Check ($bytes.Length -le 1048576) 'cdp_request_limit'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $cancel = [Threading.CancellationTokenSource]::new($TimeoutMs)
    try {
        [void](Wait-SCSAsync ($Connection.Socket.SendAsync([ArraySegment[byte]]::new($bytes), [Net.WebSockets.WebSocketMessageType]::Text, $true, $cancel.Token)) $clock $TimeoutMs 'cdp_send_timeout')
        while ($true) {
            $message = Read-SCSCDPMessage $Connection.Socket $cancel.Token $clock $TimeoutMs
            $reply = Read-SCSCDPReply $message $id
            if ($reply.Matched) { return $reply.Value }
        }
    } finally { $cancel.Cancel(); $cancel.Dispose() }
}

function Get-SCSExceptionCode($Details) {
    # Keep the shared assertion ID, never the browser stack or page-derived text.
    if ($Details -isnot [PSCustomObject]) { return 'shared_probe_exception' }
    $exception = Read-Property $Details 'exception'
    if ($exception -isnot [PSCustomObject]) { return 'shared_probe_exception' }
    $description = Read-Property $exception 'description'
    if ($description -isnot [string]) { return 'shared_probe_exception' }
    $match = [regex]::Match($description, '^Error: ([a-z_]{1,64})(?:\r?\n|$)')
    if ($match.Success) { return $match.Groups[1].Value }
    return 'shared_probe_exception'
}

function Evaluate-SCSValue($Connection, [string]$Expression) {
    $response = Invoke-SCSCDP $Connection 'Runtime.evaluate' @{expression = $Expression; returnByValue = $true; awaitPromise = $true}
    $exception = Read-Property $response 'exceptionDetails'
    if ($null -ne $exception) {
        $code = Get-SCSExceptionCode $exception
        if ($code -cin @('horizontal_rule_style', 'vertical_rule_style')) {
            # These fixed numeric measurements contain no page text or exception stack.
            $measure = Invoke-SCSCDP $Connection 'Runtime.evaluate' @{expression = "(()=>{const h=document.querySelector('.hr'),v=document.querySelector('.vr');return {dpr:devicePixelRatio,hAuthored:parseFloat(h.style.borderBottomWidth),vAuthored:parseFloat(v.style.borderLeftWidth),hComputed:parseFloat(getComputedStyle(h).borderBottomWidth),vComputed:parseFloat(getComputedStyle(v).borderLeftWidth),hDotted:getComputedStyle(h).borderBottomStyle==='dotted',vDouble:getComputedStyle(v).borderLeftStyle==='double'}})()"; returnByValue = $true}
            [Console]::Error.WriteLine((@{event = 'scs-rule-metrics'; values = (Read-Property (Read-Property $measure 'result') 'value')} | ConvertTo-Json -Depth 4 -Compress))
        }
        Assert-Check $false $code
    }
    $remote = Read-Property $response 'result'
    Assert-Check ($remote -is [PSCustomObject]) 'invalid_evaluation_result'
    return ,(Read-Property $remote 'value')
}

function Assert-SCSFinite($Value, [double]$Minimum, [double]$Maximum) {
    Assert-Check (($Value -is [int] -or $Value -is [long] -or $Value -is [double] -or $Value -is [decimal])) 'invalid_native_number'
    $number = [double]$Value
    Assert-Check (-not [double]::IsNaN($number) -and -not [double]::IsInfinity($number) -and $number -ge $Minimum -and $number -le $Maximum) 'invalid_native_number'
}

function Assert-SCSAction($Action) {
    Assert-Check ($Action -is [PSCustomObject]) 'invalid_native_action'
    $kind = Read-Property $Action 'kind'
    Assert-Check ($kind -is [string] -and $kind -cin @('key', 'click', 'wheel', 'none')) 'invalid_native_action_kind'
    if ($kind -ceq 'none') { return }
    if ($kind -ceq 'key') {
        $key = Read-Property $Action 'key'
        $code = Read-Property $Action 'code'
        $vk = Read-Property $Action 'vk'
        Assert-Check ($key -is [string] -and $code -is [string] -and $key -ceq $code) 'invalid_native_key'
        $keys = @{Space = 32; Tab = 9; ArrowRight = 39}
        Assert-Check ($key -cin @('Space', 'Tab', 'ArrowRight') -and $keys.ContainsKey($key) -and ($vk -is [int] -or $vk -is [long]) -and $vk -eq $keys[$key]) 'invalid_native_key'
    } else {
        Assert-SCSFinite (Read-Property $Action 'x') 0 1000000
        Assert-SCSFinite (Read-Property $Action 'y') 0 1000000
        if ($kind -ceq 'wheel') {
            Assert-SCSFinite (Read-Property $Action 'deltaX') -10000 10000
            Assert-SCSFinite (Read-Property $Action 'deltaY') -10000 10000
        }
    }
}

function Send-SCSAction($Connection, $Action) {
    Assert-SCSAction $Action
    if ($Action.kind -ceq 'none') { return }
    if ($Action.kind -ceq 'key') {
        $key = if ($Action.key -ceq 'Space') {' '} else {$Action.key}
        foreach ($phase in @('keyDown', 'keyUp')) {
            [void](Invoke-SCSCDP $Connection 'Input.dispatchKeyEvent' @{type = $phase; key = $key; code = $Action.code; windowsVirtualKeyCode = $Action.vk; nativeVirtualKeyCode = $Action.vk})
        }
    } elseif ($Action.kind -ceq 'click') {
        [void](Invoke-SCSCDP $Connection 'Input.dispatchMouseEvent' @{type = 'mousePressed'; x = $Action.x; y = $Action.y; button = 'left'; buttons = 1; clickCount = 1})
        [void](Invoke-SCSCDP $Connection 'Input.dispatchMouseEvent' @{type = 'mouseReleased'; x = $Action.x; y = $Action.y; button = 'left'; buttons = 0; clickCount = 1})
    } else {
        [void](Invoke-SCSCDP $Connection 'Input.dispatchMouseEvent' @{type = 'mouseWheel'; x = $Action.x; y = $Action.y; deltaX = $Action.deltaX; deltaY = $Action.deltaY; modifiers = 0})
    }
    Start-Sleep -Milliseconds $(if ($Action.kind -ceq 'wheel') {500} else {100})
}

function Initialize-SCSWindowApi {
    if ($null -ne ('Ts5250.SCSNativeWindow' -as [Type])) { return }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace Ts5250 {
  [StructLayout(LayoutKind.Sequential)] public struct SCSPoint { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct SCSRect { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct SCSMouseInput {
    public int dx, dy; public uint mouseData, flags, time; public UIntPtr extra;
  }
  [StructLayout(LayoutKind.Sequential)] public struct SCSInput { public uint type; public SCSMouseInput mouse; }
  [StructLayout(LayoutKind.Sequential)] public struct SCSLastInput { public uint size, time; }
  public static class SCSNativeWindow {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr handle);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr handle, int command);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr handle, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr handle, out uint pid);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr handle, out SCSRect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr handle, ref SCSPoint point);
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(SCSPoint point);
    [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr handle, uint flags);
    [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out SCSPoint point);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref SCSLastInput info);
    [DllImport("user32.dll")] public static extern uint SendInput(uint count, SCSInput[] inputs, int size);
    // D33: mouse-only INPUT retains native union alignment on both supported pointer widths.
    public static int InputSize() { return Marshal.SizeOf(typeof(SCSInput)); }
    public static uint Mouse(uint flags) {
      SCSInput input = new SCSInput(); input.mouse.flags = flags;
      return SendInput(1, new SCSInput[] {input}, InputSize());
    }
    public static uint Click() {
      SCSInput down = new SCSInput(), up = new SCSInput(); down.mouse.flags = 2; up.mouse.flags = 4;
      return SendInput(2, new SCSInput[] {down, up}, InputSize());
    }

  }
}
'@
    Assert-Check ([Ts5250.SCSNativeWindow]::InputSize() -eq $(if ([IntPtr]::Size -eq 8) {40} else {28})) 'native_input_layout_failed'
}

# D33: isolate native calls so guard and failure cleanup tests never inject real input.
function New-SCSInputApi {
    $api = [PSCustomObject]@{}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Raise -Value { param($Handle)
        [void][Ts5250.SCSNativeWindow]::ShowWindow($Handle, 9)
        return [Ts5250.SCSNativeWindow]::SetWindowPos($Handle, [IntPtr]::Zero, 0, 0, 0, 0, 83)
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Owner -Value { param($Handle)
        $ownerId = [uint32]0
        [void][Ts5250.SCSNativeWindow]::GetWindowThreadProcessId($Handle, [ref]$ownerId)
        return $ownerId
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Point -Value { param($Handle)
        $rect = New-Object Ts5250.SCSRect
        Assert-Check ([Ts5250.SCSNativeWindow]::GetClientRect($Handle, [ref]$rect)) 'native_client_rect_failed'
        Assert-Check ($rect.Right -gt 8 -and $rect.Bottom -gt 8) 'native_client_too_small'
        $point = New-Object Ts5250.SCSPoint
        $point.X = 8; $point.Y = 8
        Assert-Check ([Ts5250.SCSNativeWindow]::ClientToScreen($Handle, [ref]$point)) 'native_client_point_failed'
        return $point
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Hit -Value { param($Point)
        return [Ts5250.SCSNativeWindow]::GetAncestor([Ts5250.SCSNativeWindow]::WindowFromPoint($Point), 2)
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Released -Value {
        foreach ($key in @(1, 2, 4, 5, 6)) {
            if (([int][Ts5250.SCSNativeWindow]::GetAsyncKeyState($key) -band 32768) -ne 0) { return $false }
        }
        return $true
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Cursor -Value {
        $point = New-Object Ts5250.SCSPoint
        Assert-Check ([Ts5250.SCSNativeWindow]::GetCursorPos([ref]$point)) 'native_cursor_read_failed'
        return $point
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Move -Value { param($Point)
        return [Ts5250.SCSNativeWindow]::SetCursorPos($Point.X, $Point.Y)
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Stamp -Value {
        $info = New-Object Ts5250.SCSLastInput
        $info.size = [Runtime.InteropServices.Marshal]::SizeOf($info)
        Assert-Check ([Ts5250.SCSNativeWindow]::GetLastInputInfo([ref]$info)) 'native_input_stamp_failed'
        return $info.time
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Click -Value { return [Ts5250.SCSNativeWindow]::Click() }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Release -Value { return [Ts5250.SCSNativeWindow]::Mouse(4) }
    return $api
}

# Ownership and hit testing are repeated immediately before input, after positioning the cursor.
function Assert-SCSClickTarget($Child, [IntPtr]$Handle, $Point, $Api) {
    Assert-Check (-not $Child.Process.HasExited) 'owned_process_exited'
    $Child.Process.Refresh()
    Assert-Check ($Handle -ne [IntPtr]::Zero -and $Child.Process.MainWindowHandle -eq $Handle) 'native_click_handle_changed'
    Assert-Check ($Api.Owner($Handle) -eq $Child.Process.Id) 'native_click_foreign_owner'
    Assert-Check ($Api.Hit($Point) -eq $Handle) 'native_click_obstructed'
    Assert-Check ($Api.Released()) 'native_mouse_button_held'
}

# Only the initial activation uses OS input, before shared JS trusted-event listeners exist.
function Start-SCSInputLease($Child, $Api) {
    $Child.Process.Refresh()
    $handle = $Child.Process.MainWindowHandle
    Assert-Check ($handle -ne [IntPtr]::Zero -and -not $Child.Process.HasExited) 'native_click_window_missing'
    Assert-Check ($Api.Owner($handle) -eq $Child.Process.Id) 'native_click_foreign_owner'
    Assert-Check ($Api.Released()) 'native_mouse_button_held'
    Assert-Check ($Api.Raise($handle)) 'native_window_raise_failed'
    $point = $Api.Point($handle)
    Assert-SCSClickTarget $Child $handle $point $Api
    $lease = [PSCustomObject]@{Api = $Api; Original = $Api.Cursor(); Point = $point; Stamp = $Api.Stamp(); Moved = $false}
    $accepted = $false
    try {
        Assert-Check ($Api.Move($point)) 'native_cursor_move_failed'
        $lease.Moved = $true
        Assert-SCSClickTarget $Child $handle $point $Api
        $positioned = $Api.Cursor()
        Assert-Check ($positioned.X -eq $point.X -and $positioned.Y -eq $point.Y) 'native_cursor_position_changed'
        Assert-Check ($Api.Stamp() -eq $lease.Stamp) 'native_input_intervened'
        $sent = [uint32]0
        try {
            $sent = $Api.Click()
            Assert-Check ($sent -eq 2) 'native_click_partial'
        } finally {
            # A partial/throwing insertion can leave LEFTDOWN queued; always attempt matching UP.
            if ($sent -ne 2) { Assert-Check ($Api.Release() -eq 1) 'native_mouse_release_failed' }
        }
        $lease.Stamp = $Api.Stamp()
        $accepted = $true
        return $lease
    } finally {
        if (-not $accepted) { Complete-SCSInputLease $lease }
    }
}

# Restore only while the cursor and last OS-input timestamp still belong to this fixture.
function Complete-SCSInputLease($Lease) {
    if ($null -eq $Lease -or -not $Lease.Moved) { return }
    $current = $Lease.Api.Cursor()
    if ($current.X -eq $Lease.Point.X -and $current.Y -eq $Lease.Point.Y -and
        $Lease.Api.Stamp() -eq $Lease.Stamp -and $Lease.Api.Released()) {
        Assert-Check ($Lease.Api.Move($Lease.Original)) 'native_cursor_restore_failed'
    }
    $Lease.Moved = $false
}

function Focus-SCSWindow($Connection) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 5) {
        Assert-Check (-not $Connection.Child.Process.HasExited) 'owned_process_exited'
        $Connection.Child.Process.Refresh()
        $handle = $Connection.Child.Process.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero) {
            [void][Ts5250.SCSNativeWindow]::ShowWindow($handle, 9)
            [void][Ts5250.SCSNativeWindow]::SetForegroundWindow($handle)
            [void](Invoke-SCSCDP $Connection 'Page.bringToFront' @{})
            $focus = Evaluate-SCSValue $Connection 'document.hasFocus()'
            if ($focus -is [bool] -and $focus -and [Ts5250.SCSNativeWindow]::GetForegroundWindow() -eq $handle) { return }
        }
        Start-Sleep -Milliseconds 100
    }
    Assert-Check $false 'native_document_focus_failed'
}

function Invoke-SCSFixture([string]$Kind, [int]$ExpectedSteps, [string]$ProbeSource) {
    $ownedRoot = New-SCSOwnedTemp
    $child = $null
    $generator = $null
    $socket = $null
    $released = $false
    $inputLease = $null
    try {
        $script:Stage = $Kind + '-fixture'
        $generated = Join-Path $ownedRoot 'generated.html'
        $generator = Start-SCSProcess $FixtureBinary @($generated, $Kind)
        Wait-OwnedExit $generator $true
        Complete-SCSProcess $generator
        $generator = $null
        Assert-Check ([IO.File]::Exists($generated) -and ([IO.FileInfo]::new($generated)).Length -le 16777216) 'fixture_output_missing_or_large'
        $html = [IO.File]::ReadAllText($generated, [Text.UTF8Encoding]::new($false, $true))
        $webRoot = Join-Path $ownedRoot 'web'
        [void][IO.Directory]::CreateDirectory($webRoot)
        # This marker belongs to the temporary server copy, never the renderer's generated artifact.
        [IO.File]::WriteAllText((Join-Path $webRoot 'index.html'), ($html + '<div id="app"></div>'), [Text.UTF8Encoding]::new($false))
        $port = Get-CDPCandidatePort
        $profile = Join-Path $ownedRoot 'profile'
        $script:Stage = $Kind + '-launch'
        $child = Start-SCSProcess (Join-Path $BinaryRoot 'ts5250-desktop.exe') @('--web-root', $webRoot, '--smoke-test') $profile $port
        $ready = Wait-Event $child 'server-ready'
        [void](Wait-Event $child 'window-ready')
        $target = Wait-SCSCDPTarget $child $ready.url $port
        $socket = [Net.WebSockets.ClientWebSocket]::new()
        $connection = [PSCustomObject]@{Socket = $socket; Child = $child; NextId = 0}
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $cancel = [Threading.CancellationTokenSource]::new(5000)
        try { [void](Wait-SCSAsync ($socket.ConnectAsync($target.Endpoint, $cancel.Token)) $clock 5000 'cdp_connect_timeout') } finally {$cancel.Cancel(); $cancel.Dispose()}
        $script:Stage = $Kind + '-focus'
        $inputLease = Start-SCSInputLease $child (New-SCSInputApi)
        Focus-SCSWindow $connection
        $injected = Evaluate-SCSValue $connection ($ProbeSource + "`n;true")
        Assert-Check ($injected -is [bool] -and $injected) 'shared_probe_injection_failed'
        $initial = Evaluate-SCSValue $connection ('window.__scsProbe.initialize(' + (ConvertTo-Json $Kind -Compress) + ')')
        $count = Read-Property $initial 'actionCount'
        Assert-Check (($count -is [int] -or $count -is [long]) -and $count -eq $ExpectedSteps) 'invalid_action_count'
        for ($index = 0; $index -lt $count; $index++) {
            $script:Stage = $Kind + '-prepare-' + $index
            Focus-SCSWindow $connection
            $action = Evaluate-SCSValue $connection ('window.__scsProbe.prepare(' + $index + ')')
            $script:Stage = $Kind + '-dispatch-' + $index
            Send-SCSAction $connection $action
            $script:Stage = $Kind + '-verify-' + $index
            $verified = Evaluate-SCSValue $connection ('window.__scsProbe.verify(' + $index + ')')
            $ok = Read-Property $verified 'ok'
            $verifiedIndex = Read-Property $verified 'index'
            Assert-Check ($ok -is [bool] -and $ok -and ($verifiedIndex -is [int] -or $verifiedIndex -is [long]) -and $verifiedIndex -eq $index) 'invalid_verification_result'
        }
        $script:Stage = $Kind + '-summary'
        Focus-SCSWindow $connection
        $summary = Evaluate-SCSValue $connection 'window.__scsProbe.summary()'
        $ok = Read-Property $summary 'ok'
        $fonts = Read-Property $summary 'fontCandidates'
        $summaryKind = Read-Property $summary 'kind'
        $summarySteps = Read-Property $summary 'steps'
        Assert-Check ($ok -is [bool] -and $ok -and $summaryKind -is [string] -and $summaryKind -ceq $Kind -and ($summarySteps -is [int] -or $summarySteps -is [long]) -and $summarySteps -eq $ExpectedSteps) 'invalid_probe_summary'
        Assert-Check (($fonts -is [int] -or $fonts -is [long]) -and $fonts -eq 7) 'invalid_probe_summary'
        $socket.Dispose()
        $socket = $null
        $script:Stage = $Kind + '-close'
        Close-OwnedWindow $child
        return [PSCustomObject]@{engine = 'native-webview2'; kind = $Kind; steps = $count; fontCandidates = $fonts; ok = $true; trustedInput = $true; documentFocus = $true; noNodePath = $true}
    } finally {
        try { Complete-SCSInputLease $inputLease } finally {
            if ($null -ne $socket) { $socket.Dispose() }
            try {
                Complete-SCSProcess $generator
                Complete-SCSProcess $child
                $released = $true
            } finally {
                if ($released) { Remove-SCSOwnedTemp $ownedRoot }
            }
        }
    }
}

try {
    Assert-Check ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) 'windows_required'
    $BinaryRoot = [IO.Path]::GetFullPath($BinaryRoot)
    if ($FixtureBinary -eq '') { $FixtureBinary = Join-Path $BinaryRoot 'examples\scs_html_fixture.exe' }
    $FixtureBinary = [IO.Path]::GetFullPath($FixtureBinary)
    Assert-Check ([IO.File]::Exists((Join-Path $BinaryRoot 'ts5250-desktop.exe')) -and [IO.File]::Exists($FixtureBinary)) 'compiled_binaries_missing'
    $probePath = Join-Path $PSScriptRoot 'scs-html-native-probe.js'
    Assert-Check ([IO.File]::Exists($probePath) -and ([IO.FileInfo]::new($probePath)).Length -le 1048576) 'shared_probe_missing_or_large'
    $probeSource = [IO.File]::ReadAllText($probePath, [Text.UTF8Encoding]::new($false, $true))
    $manifestPath = Join-Path $PSScriptRoot 'scs-html-native-cases.json'
    Assert-Check ([IO.File]::Exists($manifestPath) -and ([IO.FileInfo]::new($manifestPath)).Length -le 65536) 'manifest_missing_or_large'
    $cases = Convert-SCSManifest ([IO.File]::ReadAllText($manifestPath, [Text.UTF8Encoding]::new($false, $true)))
    $manifestJson = @{version = 1; cases = @($cases | ForEach-Object { @{name = $_.Item1; expectedSteps = $_.Item2} })} | ConvertTo-Json -Depth 4 -Compress
    $probeSource = 'window.__scsProbeManifest=' + $manifestJson + ";`n" + $probeSource
    Initialize-SCSWindowApi
    $results = [Collections.Generic.List[object]]::new()
    foreach ($case in $cases) {
        $results.Add((Invoke-SCSFixture $case.Item1 $case.Item2 $probeSource))
    }
    Assert-SCSResults $cases ($results.ToArray())
    foreach ($result in $results) { [Console]::Out.WriteLine(($result | ConvertTo-Json -Compress)) }

} catch {
    [Console]::Error.WriteLine((@{event = 'scs-native-failed'; stage = $script:Stage; reason = $script:FailureCode} | ConvertTo-Json -Compress))
    exit 1
}
