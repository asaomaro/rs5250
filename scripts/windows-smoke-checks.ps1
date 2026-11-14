# Validate the actual smoke helpers without running a GUI or connecting to a host.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$script:FailureCode = 'helper_check'
$source = Join-Path $PSScriptRoot 'windows-smoke.ps1'
$tokens = $null
$parseErrors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile($source, [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count -ne 0) { throw 'smoke_parser_failed' }
$wanted = @('Assert-Check', 'Read-Property', 'Assert-FalseProperty', 'Assert-OwnedUri', 'Quote-NativeArgument', 'Assert-ListenerClosed', 'Pump-Events')
foreach ($definition in $ast.FindAll({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] }, $true)) {
    if ($definition.Name -in $wanted) { . ([ScriptBlock]::Create($definition.Extent.Text)) }
}

function Expect-Rejected([ScriptBlock]$Action) {
    $rejected = $false
    try { & $Action } catch { $rejected = $true }
    if (-not $rejected) { throw 'invalid_shape_was_accepted' }
}

# Invalid containers must remain arrays, including empty and singleton arrays.
foreach ($json in @('{"enabled":[false]}', '{"enabled":[true]}', '{"enabled":[]}', '{"enabled":null}', '{"enabled":0}', '{"enabled":"false"}', '{"enabled":{}}', '{"enabled":true}', '{}')) {
    $value = ConvertFrom-Json -InputObject $json
    Expect-Rejected { Assert-FalseProperty $value 'enabled' }
}
Assert-FalseProperty (ConvertFrom-Json '{"enabled":false}') 'enabled'
foreach ($json in @('{"flag":[]}', '{"flag":[true]}', '{"flag":[false]}', '{"flag":[[true]]}')) {
    $value = Read-Property (ConvertFrom-Json $json) 'flag'
    Assert-Check ($value -is [Array] -and $value -isnot [bool]) 'array_shape_was_lost'
}
function Probe-Event([string]$Json) {
    $reader = [IO.StringReader]::new($Json + "`n")
    try {
        $child = [PSCustomObject]@{
            Process = [PSCustomObject]@{ StandardOutput = $reader }
            Reads = @{ Out = $reader.ReadLineAsync(); Err = $null }
            Records = [Collections.Generic.List[object]]::new()
        }
        Pump-Events $child
        return ,$child.Records.ToArray()
    } finally { $reader.Dispose() }
}
foreach ($json in @('{"event":["webview-ready"],"launcher":true,"initialApis":true,"emptyVisible":true}', '{"event":null}', '{"event":42}')) {
    $events = Probe-Event $json
    Assert-Check ($events.Count -eq 0) 'invalid_event_container_accepted'
}
$events = Probe-Event '{"event":"webview-ready","launcher":[true],"initialApis":true,"emptyVisible":true}'
Assert-Check ($events.Count -eq 1 -and -not $events[0].launcher) 'invalid_render_boolean_accepted'
$events = Probe-Event '{"event":"webview-ready","launcher":true,"initialApis":true,"emptyVisible":true}'
Assert-Check ($events.Count -eq 1 -and $events[0].launcher) 'valid_render_boolean_rejected'
foreach ($uri in @('http://localhost:1234/', 'http://user@127.0.0.1:1234/', 'http://127.0.0.1:0/', 'https://127.0.0.1:1234/')) {
    Expect-Rejected { [void](Assert-OwnedUri $uri) }
}
[void](Assert-OwnedUri 'http://127.0.0.1:1234/')
foreach ($pair in @(@('', '""'), @('plain', '"plain"'), @('two words\', '"two words\\"'), @('a"b', '"a\"b"'))) {
    Assert-Check ((Quote-NativeArgument $pair[0]) -ceq $pair[1]) 'native_argument_quoting_failed'
}
$listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
$listener.Start()
$url = 'http://127.0.0.1:' + $listener.LocalEndpoint.Port + '/'
try { Expect-Rejected { Assert-ListenerClosed $url } } finally { $listener.Stop() }
Assert-ListenerClosed $url
[Console]::Out.WriteLine('{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}')
