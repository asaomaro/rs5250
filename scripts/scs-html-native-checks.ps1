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

# D33 mocks expose ownership/obstruction/button/partial-send paths without Win32 input.
function New-SCSInputFixture {
    $process = [PSCustomObject]@{HasExited = $false; MainWindowHandle = [IntPtr]123; Id = 456}
    Add-Member -InputObject $process -MemberType ScriptMethod -Name Refresh -Value {}
    $api = [PSCustomObject]@{
        OwnerId = 456; HitHandle = [IntPtr]123; ButtonsUp = $true; RaiseOk = $true
        CursorPoint = [PSCustomObject]@{X = 30; Y = 40}; InputStamp = [uint32]10
        Sent = 2; ClickThrows = $false; ReleaseSent = 1; Clicks = 0; Releases = 0; Moves = 0
        MoveOk = $true; ObstructAfterMove = $false; InterveneAfterMove = $false; ClipMove = $false
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Owner -Value {param($Handle) return $this.OwnerId}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Raise -Value {param($Handle) return $this.RaiseOk}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Point -Value {param($Handle) return [PSCustomObject]@{X = 8; Y = 8}}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Hit -Value {param($Point) return $this.HitHandle}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Released -Value {return $this.ButtonsUp}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Cursor -Value {return $this.CursorPoint}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Stamp -Value {return $this.InputStamp}
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Move -Value {param($Point)
        $this.Moves++
        if ($this.MoveOk) { $this.CursorPoint = $Point }
        if ($this.ClipMove) { $this.CursorPoint = [PSCustomObject]@{X = 9; Y = 9} }
        if ($this.ObstructAfterMove) { $this.HitHandle = [IntPtr]999 }
        if ($this.InterveneAfterMove) { $this.InputStamp++ }
        return $this.MoveOk
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Click -Value {
        $this.Clicks++
        if ($this.ClickThrows) {throw 'synthetic_insert_failure'}
        $this.InputStamp++
        return $this.Sent
    }
    Add-Member -InputObject $api -MemberType ScriptMethod -Name Release -Value {$this.Releases++; $this.InputStamp++; return $this.ReleaseSent}
    return [PSCustomObject]@{Child = [PSCustomObject]@{Process = $process}; Api = $api}
}
Assert-Check ([Ts5250.SCSNativeWindow]::InputSize() -eq $(if ([IntPtr]::Size -eq 8) {40} else {28})) 'native_input_size'
$fixture = New-SCSInputFixture
$lease = Start-SCSInputLease $fixture.Child $fixture.Api
Assert-Check ($fixture.Api.Clicks -eq 1 -and $fixture.Api.Releases -eq 0 -and $fixture.Api.Moves -eq 1) 'initial_native_click_count'
Complete-SCSInputLease $lease
Complete-SCSInputLease $lease
Assert-Check ($fixture.Api.Moves -eq 2 -and $fixture.Api.CursorPoint.X -eq 30 -and $fixture.Api.CursorPoint.Y -eq 40) 'cursor_lease_restore'
foreach ($change in @('cursor', 'stamp', 'buttons')) {
    $fixture = New-SCSInputFixture
    $lease = Start-SCSInputLease $fixture.Child $fixture.Api
    if ($change -ceq 'cursor') { $fixture.Api.CursorPoint = [PSCustomObject]@{X = 50; Y = 60} } elseif ($change -ceq 'stamp') { $fixture.Api.InputStamp++ } else { $fixture.Api.ButtonsUp = $false }
    Complete-SCSInputLease $lease
    Assert-Check ($fixture.Api.Moves -eq 1) 'user_input_cursor_was_restored'
}
foreach ($guard in @('owner', 'hit', 'buttons', 'raise', 'exited', 'handle', 'obstruct-after-move', 'input-after-move', 'clipped', 'move')) {
    $fixture = New-SCSInputFixture
    switch ($guard) {
        'owner' {$fixture.Api.OwnerId = 999}
        'hit' {$fixture.Api.HitHandle = [IntPtr]999}
        'buttons' {$fixture.Api.ButtonsUp = $false}
        'raise' {$fixture.Api.RaiseOk = $false}
        'exited' {$fixture.Child.Process.HasExited = $true}
        'handle' {$fixture.Child.Process.MainWindowHandle = [IntPtr]::Zero}
        'obstruct-after-move' {$fixture.Api.ObstructAfterMove = $true}
        'input-after-move' {$fixture.Api.InterveneAfterMove = $true}
        'clipped' {$fixture.Api.ClipMove = $true}
        'move' {$fixture.Api.MoveOk = $false}
    }
    Expect-SCSRejected { Start-SCSInputLease $fixture.Child $fixture.Api }
    Assert-Check ($fixture.Api.Clicks -eq 0 -and $fixture.Api.Releases -eq 0) 'guard_injected_native_input'
}
foreach ($failure in @('zero', 'partial', 'throw', 'release')) {
    $fixture = New-SCSInputFixture
    $fixture.Api.Sent = $(if ($failure -ceq 'zero') {0} else {1})
    if ($failure -ceq 'throw') {$fixture.Api.ClickThrows = $true}
    if ($failure -ceq 'release') {$fixture.Api.ReleaseSent = 0}
    Expect-SCSRejected { Start-SCSInputLease $fixture.Child $fixture.Api }
    Assert-Check ($fixture.Api.Clicks -eq 1 -and $fixture.Api.Releases -eq 1) 'partial_input_release_missing'
}
# Guard failure before injection restores only if no external input took ownership.
$fixture = New-SCSInputFixture
$fixture.Api.ObstructAfterMove = $true
Expect-SCSRejected { Start-SCSInputLease $fixture.Child $fixture.Api }
Assert-Check ($fixture.Api.Moves -eq 2 -and $fixture.Api.CursorPoint.X -eq 30) 'pre_input_cursor_cleanup'
$fixture = New-SCSInputFixture
$fixture.Api.InterveneAfterMove = $true
Expect-SCSRejected { Start-SCSInputLease $fixture.Child $fixture.Api }
Assert-Check ($fixture.Api.Moves -eq 1) 'intervening_input_cleanup_overrode_user'

# The activation precedes shared listener injection and occurs only once, outside the action loop.
$activationCalls = @($ownAst.FindAll({param($node) $node -is [Management.Automation.Language.CommandAst] -and $node.GetCommandName() -ceq 'Start-SCSInputLease'}, $true))
$injectionCalls = @($ownAst.FindAll({param($node) $node -is [Management.Automation.Language.CommandAst] -and $node.GetCommandName() -ceq 'Evaluate-SCSValue' -and $node.Extent.Text.Contains('$ProbeSource')}, $true))
Assert-Check ($activationCalls.Count -eq 1 -and $injectionCalls.Count -eq 1 -and $activationCalls[0].Extent.StartOffset -lt $injectionCalls[0].Extent.StartOffset) 'initial_activation_order'
$loopParent = $activationCalls[0].Parent
while ($null -ne $loopParent) {
    Assert-Check (-not ($loopParent -is [Management.Automation.Language.LoopStatementAst])) 'activation_inside_action_loop'
    $loopParent = $loopParent.Parent
}

# Both wrappers consume one manifest; omitted, repeated, and changed results must fail.
$safeException = [PSCustomObject]@{exception = [PSCustomObject]@{description = "Error: paint_position`n    at synthetic"}}
Assert-Check ((Get-SCSExceptionCode $safeException) -ceq 'paint_position') 'shared_assertion_id_lost'
foreach ($value in @($null, @(), 'Error: paint_position', [PSCustomObject]@{}, [PSCustomObject]@{exception = @()}, [PSCustomObject]@{exception = [PSCustomObject]@{description = 7}}, [PSCustomObject]@{exception = [PSCustomObject]@{description = 'Error: arbitrary page text'}}, [PSCustomObject]@{exception = [PSCustomObject]@{description = 'TypeError: synthetic'}})) {
    Assert-Check ((Get-SCSExceptionCode $value) -ceq 'shared_probe_exception') 'browser_exception_content_exposed'
}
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
[Console]::Out.WriteLine('{"scs_windows_helpers":true,"invalid_shapes":true,"owned_endpoints":true,"bounded_cdp":true,"child_environment":true,"early_cleanup":true,"initial_input_guards":true}')
