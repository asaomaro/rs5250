# Exercise actual wrapper helpers without loading a GUI or accessing credentials.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$script:FailureCode = 'helper_check'
foreach ($source in @('windows-smoke.ps1', 'scs-html-native.ps1')) {
    $tokens = $null
    $parseErrors = $null
    $ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot $source), [ref]$tokens, [ref]$parseErrors)
    if ($parseErrors.Count -ne 0) { throw 'native_probe_parser_failed' }
    foreach ($definition in $ast.FindAll({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst]}, $true)) {
        . ([ScriptBlock]::Create($definition.Extent.Text))
    }
}

# Verify the runtime's explicit import list, including transitive shared-helper calls.
$ownTokens = $null
$ownErrors = $null
$ownAst = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'scs-html-native.ps1'), [ref]$ownTokens, [ref]$ownErrors)
$assignment = @($ownAst.FindAll({param($node) $node -is [Management.Automation.Language.AssignmentStatementAst] -and $node.Left.Extent.Text -ceq '$helperNames'}, $true))
Assert-Check ($assignment.Count -eq 1) 'explicit_helper_allowlist_missing'
$imports = @($assignment[0].Right.FindAll({param($node) $node -is [Management.Automation.Language.StringConstantExpressionAst]}, $true) | ForEach-Object {$_.Value})
$sharedTokens = $null
$sharedErrors = $null
$sharedAst = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'windows-smoke.ps1'), [ref]$sharedTokens, [ref]$sharedErrors)
$sharedDefinitions = @{}
foreach ($definition in $sharedAst.FindAll({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst]}, $true)) { $sharedDefinitions[$definition.Name] = $definition }
$required = [Collections.Generic.Queue[string]]::new()
foreach ($command in $ownAst.FindAll({param($node) $node -is [Management.Automation.Language.CommandAst]}, $true)) {
    $name = $command.GetCommandName()
    if ($null -ne $name -and $sharedDefinitions.ContainsKey($name)) { $required.Enqueue($name) }
}
$visited = @{}
while ($required.Count -gt 0) {
    $name = $required.Dequeue()
    if ($visited.ContainsKey($name)) { continue }
    $visited[$name] = $true
    Assert-Check ($name -in $imports) 'shared_helper_dependency_not_imported'
    foreach ($command in $sharedDefinitions[$name].Body.FindAll({param($node) $node -is [Management.Automation.Language.CommandAst]}, $true)) {
        $dependency = $command.GetCommandName()
        if ($null -ne $dependency -and $sharedDefinitions.ContainsKey($dependency)) { $required.Enqueue($dependency) }
    }
}
foreach ($name in $imports) { Assert-Check ($sharedDefinitions.ContainsKey($name)) 'imported_shared_helper_missing' }
Initialize-SCSWindowApi
Assert-Check ($null -ne ('Ts5250.SCSNativeWindow' -as [Type])) 'native_focus_api_compile_failed'

function Expect-SCSRejected([ScriptBlock]$Action) {
    $rejected = $false
    try { [void](& $Action) } catch { $rejected = $true }
    if (-not $rejected) { throw 'invalid_shape_accepted' }
}

# Both wrappers consume one manifest; omitted, repeated, and changed results must fail.
$manifestText = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'scs-html-native-cases.json'))
$cases = Convert-SCSManifest $manifestText
Assert-Check ($cases.Count -gt 0 -and $cases.IsReadOnly) 'manifest_not_readonly'
Expect-SCSRejected { $cases[0] = $cases[0] }
$results = @($cases | ForEach-Object { [PSCustomObject]@{ok = $true; kind = $_.Item1; steps = $_.Item2; fontCandidates = 7} })
Assert-SCSResults $cases $results
Expect-SCSRejected { Assert-SCSResults $cases @($results | Select-Object -Skip 1) }
Expect-SCSRejected { Assert-SCSResults $cases @($results + $results[0]) }
$wrong = @($results | ForEach-Object { [PSCustomObject]@{ok = $true; kind = $_.kind; steps = $_.steps; fontCandidates = 7} })
$wrong[0].steps++
Expect-SCSRejected { Assert-SCSResults $cases $wrong }
$singleton = Convert-SCSManifest '{"version":1,"cases":[{"name":"test","expectedSteps":1}]}'
Assert-Check ($singleton.Count -eq 1 -and $singleton[0].Item1 -ceq 'test') 'manifest_singleton'
foreach ($text in @('null', '[]', '{}', '{"version":true,"cases":[]}', '{"version":1,"cases":[]}', '{"version":1,"cases":{}}', '{"version":1,"cases":[null]}', '{"version":1,"cases":[{"name":"test","expectedSteps":true}]}', '{"version":1,"cases":[{"name":"test","expectedSteps":1.0}]}', '{"version":1,"cases":[{"name":"test","expectedSteps":0}]}', '{"version":1,"cases":[{"name":"test","expectedSteps":513}]}', '{"version":1,"cases":[{"name":"../test","expectedSteps":1}]}', '{"version":1,"cases":[{"name":"test","expectedSteps":1,"extra":1}]}', '{"version":1,"cases":[{"name":"test","expectedSteps":1},{"name":"test","expectedSteps":1}]}', '{"version":1,"version":1,"cases":[{"name":"test","expectedSteps":1}]}', '{"version":1,"cases":[{"name":"test","name":"test","expectedSteps":1}]}', '{"version":1,"cases":[{"name":"t\u0065st","expectedSteps":1}]}')) {
    Expect-SCSRejected { Convert-SCSManifest $text }
}

$ownedUrl = 'http://127.0.0.1:12345/'
$endpoint = 'ws://127.0.0.1:23456/devtools/page/test-1'
foreach ($value in @($null, @(), @($endpoint), 12, $true, 'ws://localhost:23456/devtools/page/test-1', 'wss://127.0.0.1:23456/devtools/page/test-1', 'ws://user@127.0.0.1:23456/devtools/page/test-1', 'ws://127.0.0.1:23457/devtools/page/test-1', ($endpoint + '?token=x'), ($endpoint + '#fragment'))) {
    Expect-SCSRejected { [void](Assert-CDPEndpoint $value 23456) }
}
[void](Assert-CDPEndpoint $endpoint 23456)
foreach ($text in @('{}', 'null', '42', '"value"', '{"items":[]}')) {
    Expect-SCSRejected { [void](Convert-SCSCDPTargetList $text) }
}
$empty = Convert-SCSCDPTargetList '[]'
Assert-Check ($empty -is [Array] -and $empty.Count -eq 0) 'empty_target_array_lost'
$targetJson = '[{"type":"page","url":"http://127.0.0.1:12345/","webSocketDebuggerUrl":"ws://127.0.0.1:23456/devtools/page/test-1"}]'
$targets = Convert-SCSCDPTargetList $targetJson
Assert-Check ($targets -is [Array] -and $targets.Count -eq 1) 'singleton_target_array_lost'
$selected = Select-SCSCDPTarget $targets $ownedUrl 23456
Assert-Check ($selected.Endpoint.AbsoluteUri -ceq $endpoint) 'owned_target_rejected'
$other = Convert-SCSCDPTargetList '[{"type":"page","url":"http://127.0.0.1:12346/","webSocketDebuggerUrl":"ws://127.0.0.1:23456/devtools/page/test-1"}]'
Assert-Check ($null -eq (Select-SCSCDPTarget $other $ownedUrl 23456)) 'foreign_target_selected'
foreach ($value in @($null, 12, $true, 'value', [PSCustomObject]@{type = 'page'; url = $ownedUrl})) {
    Expect-SCSRejected { [void](Select-SCSCDPTarget $value $ownedUrl 23456) }
}
foreach ($text in @('[null]', '[42]', '[[]]', '[{"type":["page"],"url":"http://127.0.0.1:12345/"}]', '[{"type":"page","url":["http://127.0.0.1:12345/"]}]', '[{"type":"page","url":"http://127.0.0.1:12345/","webSocketDebuggerUrl":["ws://127.0.0.1:23456/devtools/page/test-1"]}]')) {
    $invalid = Convert-SCSCDPTargetList $text
    Expect-SCSRejected { [void](Select-SCSCDPTarget $invalid $ownedUrl 23456) }
}
$duplicate = Convert-SCSCDPTargetList ($targetJson.Substring(0, $targetJson.Length - 1) + ',' + $targetJson.Substring(1))
Expect-SCSRejected { [void](Select-SCSCDPTarget $duplicate $ownedUrl 23456) }

foreach ($text in @('null', '[]', '12', 'true', '"value"', '{"id":null,"method":"Page.test","result":{}}', '{"id":[1],"result":{}}', '{"id":true,"result":{}}', '{"id":"1","result":{}}', '{"id":0,"result":{}}', '{"id":1.5,"result":{}}', '{"id":1,"result":[]}', '{"id":1,"result":true}', '{"id":1,"error":{"code":-1},"result":{}}', '{"method":["Page.test"]}', '{"method":"Page.test","params":[]}', '{"method":"Page.test","params":null}')) {
    $invalid = ConvertFrom-Json -InputObject $text
    Expect-SCSRejected { [void](Read-SCSCDPReply $invalid 1) }
}
$reply = Read-SCSCDPReply (ConvertFrom-Json '{"id":1,"result":{"ok":true}}') 1
Assert-Check ($reply.Matched -and $reply.Value.ok) 'valid_cdp_reply_rejected'
Assert-Check (-not (Read-SCSCDPReply (ConvertFrom-Json '{"method":"Page.test","params":{}}') 1).Matched) 'cdp_event_was_reply'
Assert-Check (-not (Read-SCSCDPReply (ConvertFrom-Json '{"id":2,"result":{}}') 1).Matched) 'foreign_cdp_id_was_reply'
foreach ($text in @('null', '[]', '42', 'true', '{"kind":["key"]}', '{"kind":"key","key":["Space"],"code":"Space","vk":32}', '{"kind":"key","key":"Space","code":"Space","vk":[32]}', '{"kind":"key","key":"Space","code":"Space","vk":true}', '{"kind":"key","key":"space","code":"space","vk":32}', '{"kind":"click","x":null,"y":1}', '{"kind":"click","x":[1],"y":1}', '{"kind":"click","x":true,"y":1}', '{"kind":"click","x":-1,"y":1}', '{"kind":"wheel","x":1,"y":1,"deltaX":{},"deltaY":0}')) {
    $invalid = ConvertFrom-Json $text
    Expect-SCSRejected { Assert-SCSAction $invalid }
}
foreach ($text in @('{"kind":"none"}', '{"kind":"key","key":"Space","code":"Space","vk":32}', '{"kind":"key","key":"Tab","code":"Tab","vk":9}', '{"kind":"key","key":"ArrowRight","code":"ArrowRight","vk":39}', '{"kind":"click","x":1.5,"y":2}', '{"kind":"wheel","x":1,"y":2,"deltaX":4096,"deltaY":0,"ticks":128}')) { Assert-SCSAction (ConvertFrom-Json $text) }
Expect-SCSRejected { Assert-SCSFinite ([double]::NaN) 0 10 }
Expect-SCSRejected { Assert-SCSFinite ([double]::PositiveInfinity) 0 10 }

$networkFailure = [Net.WebException]::new('synthetic-only', $null, [Net.WebExceptionStatus]::ConnectFailure, $null)
$wrappedFailure = [Exception]::new('synthetic-wrapper', $networkFailure)
Assert-Check (Test-SCSCDPNotReady ([PSCustomObject]@{Exception = $wrappedFailure})) 'wrapped_connect_failure_not_retried'
$protocolFailure = [Net.WebException]::new('synthetic-only', $null, [Net.WebExceptionStatus]::ProtocolError, $null)
Assert-Check (-not (Test-SCSCDPNotReady ([PSCustomObject]@{Exception = $protocolFailure}))) 'protocol_error_was_retried'

# The stronger SCS environment filter must retain every prefix removed by the shared T5 start.
$sharedSource = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'windows-smoke.ps1') -Raw
Assert-Check ($sharedSource.Contains("'^(AS400_|PUB400_|NODE_|ELECTRON_)'")) 'shared_environment_contract_changed'
$start = [Diagnostics.ProcessStartInfo]::new()
$names = @('AS400_TEST', 'PUB400_TEST', 'NODE_TEST', 'ELECTRON_TEST', 'API_SECRET_TEST', 'WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS', 'WEBVIEW2_USER_DATA_FOLDER')
foreach ($name in $names) { $start.EnvironmentVariables[$name] = 'synthetic-only' }
$parentDebug = [Environment]::GetEnvironmentVariable('WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS', 'Process')
$profile = Join-Path ([IO.Path]::GetTempPath()) 'scs-helper-synthetic-profile'
Set-SCSChildEnvironment $start $profile 23456
foreach ($name in $names | Where-Object { $_ -notlike 'WEBVIEW2_*' }) {
    Assert-Check (-not $start.EnvironmentVariables.ContainsKey($name)) 'secret_environment_retained'
}
Assert-Check ($start.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] -ceq $profile) 'owned_profile_not_set'
Assert-Check ($start.EnvironmentVariables['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] -ceq '--remote-debugging-port=23456 --remote-debugging-address=127.0.0.1') 'child_debug_not_set'
Assert-Check ([Environment]::GetEnvironmentVariable('WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS', 'Process') -ceq $parentDebug) 'parent_environment_changed'
Assert-Check (-not [IO.Directory]::Exists($start.EnvironmentVariables['PATH'])) 'node_path_not_isolated'
Set-SCSChildEnvironment $start '' 0
Assert-Check (-not $start.EnvironmentVariables.ContainsKey('WEBVIEW2_USER_DATA_FOLDER') -and -not $start.EnvironmentVariables.ContainsKey('WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS')) 'fixture_retained_debug_environment'

# These fake async sockets execute the actual bounded receive/request implementation.
function New-SCSFakeSocket([string[]]$Messages, [bool]$NeverReply = $false) {
    $socket = [PSCustomObject]@{Chunks = [Collections.Generic.Queue[object]]::new(); NeverReply = $NeverReply; Sends = 0}
    foreach ($message in $Messages) {
        $bytes = [Text.Encoding]::UTF8.GetBytes($message)
        for ($offset = 0; $offset -lt $bytes.Length; $offset += 65536) {
            $count = [Math]::Min(65536, $bytes.Length - $offset)
            $chunk = New-Object byte[] $count
            [Array]::Copy($bytes, $offset, $chunk, 0, $count)
            $socket.Chunks.Enqueue([PSCustomObject]@{Bytes = $chunk; End = ($offset + $count -eq $bytes.Length)})
        }
    }
    Add-Member -InputObject $socket -MemberType ScriptMethod -Name SendAsync -Value {
        param($Buffer, $MessageType, $End, $Token)
        $this.Sends++
        $done = [Threading.Tasks.TaskCompletionSource[bool]]::new()
        $done.SetResult($true)
        return $done.Task
    }
    Add-Member -InputObject $socket -MemberType ScriptMethod -Name ReceiveAsync -Value {
        param($Buffer, $Token)
        $done = [Threading.Tasks.TaskCompletionSource[Net.WebSockets.WebSocketReceiveResult]]::new()
        if (-not $this.NeverReply) {
            if ($this.Chunks.Count -eq 0) { throw 'fake_socket_exhausted' }
            $chunk = $this.Chunks.Dequeue()
            [Array]::Copy($chunk.Bytes, 0, $Buffer.Array, $Buffer.Offset, $chunk.Bytes.Length)
            $done.SetResult([Net.WebSockets.WebSocketReceiveResult]::new($chunk.Bytes.Length, [Net.WebSockets.WebSocketMessageType]::Text, $chunk.End))
        }
        return $done.Task
    }
    return $socket
}
function New-SCSFakeConnection($Socket, [bool]$Exited = $false) {
    return [PSCustomObject]@{Socket = $Socket; Child = [PSCustomObject]@{Process = [PSCustomObject]@{HasExited = $Exited}}; NextId = 0}
}
$socket = New-SCSFakeSocket @('{"method":"Page.test","params":{}}', '{"id":99,"result":{}}', '{"id":1,"result":{"ok":true}}')
$result = Invoke-SCSCDP (New-SCSFakeConnection $socket) 'Page.test' @{}
Assert-Check ($result.ok -and $socket.Sends -eq 1) 'cdp_matching_response_failed'
$oversize = '{"id":1,"result":{"text":"' + ('x' * 1048576) + '"}}'
$socket = New-SCSFakeSocket @($oversize)
Expect-SCSRejected { [void](Invoke-SCSCDP (New-SCSFakeConnection $socket) 'Page.test' @{}) }
$socket = New-SCSFakeSocket @() $true
$clock = [Diagnostics.Stopwatch]::StartNew()
Expect-SCSRejected { [void](Invoke-SCSCDP (New-SCSFakeConnection $socket) 'Page.test' @{} 30) }
Assert-Check ($clock.Elapsed.TotalSeconds -lt 2) 'cdp_timeout_was_unbounded'
$socket = New-SCSFakeSocket @('{"id":1,"result":{}}')
Expect-SCSRejected { [void](Invoke-SCSCDP (New-SCSFakeConnection $socket $true) 'Page.test' @{}) }
Assert-Check ($socket.Sends -eq 0) 'exited_owner_was_used'

# An unstarted process must be disposed without reading HasExited or killing another PID.
$unstarted = [PSCustomObject]@{Disposed = $false}
Add-Member -InputObject $unstarted -MemberType ScriptProperty -Name HasExited -Value { throw 'unstarted_process_was_queried' }
Add-Member -InputObject $unstarted -MemberType ScriptMethod -Name Dispose -Value {$this.Disposed = $true}
Complete-SCSProcess ([PSCustomObject]@{Started = $false; Process = $unstarted})
Assert-Check $unstarted.Disposed 'unstarted_owner_not_disposed'
# Actual windowless test children check redirected startup and cleanup through stable Process handles.
$probeExecutable = Join-Path $PSHOME 'powershell.exe'
$BinaryRoot = [IO.Path]::GetDirectoryName($probeExecutable)
$actualChild = $null
try {
    $command = '[Console]::Out.WriteLine(''{"event":"window-ready"}''); exit 0'
    $actualChild = Start-SCSProcess $probeExecutable @('-NoProfile', '-NonInteractive', '-Command', $command)
    [void](Wait-Event $actualChild 'window-ready' 10)
    Wait-OwnedExit $actualChild $true
} finally { Complete-SCSProcess $actualChild }
$actualChild = $null
$cleanupClock = [Diagnostics.Stopwatch]::StartNew()
try {
    $actualChild = Start-SCSProcess $probeExecutable @('-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 30')
} finally { Complete-SCSProcess $actualChild }
Assert-Check ($cleanupClock.Elapsed.TotalSeconds -lt 6) 'owned_child_cleanup_was_unbounded'
Expect-SCSRejected { [void](Start-SCSProcess (Join-Path ([IO.Path]::GetTempPath()) ('missing-scs-' + [Guid]::NewGuid().ToString('N') + '.exe')) @()) }
[Console]::Out.WriteLine('{"scs_windows_helpers":true,"invalid_shapes":true,"owned_endpoints":true,"bounded_cdp":true,"child_environment":true,"early_cleanup":true}')
