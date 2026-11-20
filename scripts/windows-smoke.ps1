# Windows PowerShell 5.1 smoke for already-built native binaries.
# No credentials or screenshots are read. PATH isolation applies only to children.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateNotNullOrEmpty()][string]$BinaryRoot,
    [ValidateNotNullOrEmpty()][string]$WebRoot = (Join-Path (Split-Path $PSScriptRoot -Parent) 'web')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$script:Stage = 'preflight'
$script:FailureCode = 'unexpected_failure'

function Assert-Check([bool]$Condition, [string]$Code) {
    if (-not $Condition) {
        $script:FailureCode = $Code
        throw [InvalidOperationException]::new($Code)
    }
}

function Read-Property($Value, [string]$Name) {
    if ($null -eq $Value) { return $null }
    $property = $Value.PSObject.Properties[$Name]
    # Keep singleton arrays intact so validators can reject their container type.
    if ($null -ne $property) { return ,$property.Value }
    return $null
}

function Assert-OwnedUri([string]$Text) {
    Assert-Check ($Text -cmatch '^http://127\.0\.0\.1:[0-9]{1,5}/$') 'unexpected_origin'
    $uri = [Uri]::new($Text, [UriKind]::Absolute)
    Assert-Check ($uri.Port -gt 0 -and $uri.Port -le 65535 -and $uri.UserInfo -eq '') 'unexpected_origin'
    return $uri
}

# ProcessStartInfo.Arguments uses Windows CRT quoting, including final backslashes.
function Quote-NativeArgument([string]$Value) {
    Assert-Check (-not $Value.Contains([char]0)) 'invalid_argument'
    $builder = [Text.StringBuilder]::new()
    [void]$builder.Append('"')
    $slashes = 0
    foreach ($character in $Value.ToCharArray()) {
        if ($character -eq '\') { $slashes++; continue }
        if ($character -eq '"') {
            [void]$builder.Append(('\' * (2 * $slashes + 1)))
            [void]$builder.Append('"')
        } else {
            [void]$builder.Append(('\' * $slashes))
            [void]$builder.Append($character)
        }
        $slashes = 0
    }
    [void]$builder.Append(('\' * (2 * $slashes)))
    [void]$builder.Append('"')
    return $builder.ToString()
}

function Start-OwnedProcess([string]$Executable, [string[]]$Arguments) {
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
    foreach ($name in @($start.EnvironmentVariables.Keys)) {
        if ($name -match '^(AS400_|PUB400_|NODE_|ELECTRON_)' -or $name -ieq 'TS5250_STATE_KEY') {
            $start.EnvironmentVariables.Remove($name)
        }
    }
    $emptyPath = Join-Path ([IO.Path]::GetTempPath()) ('ts5250-no-node-' + [Guid]::NewGuid().ToString('N'))
    Assert-Check (-not [IO.File]::Exists($emptyPath) -and -not [IO.Directory]::Exists($emptyPath)) 'path_isolation_failed'
    $start.EnvironmentVariables['PATH'] = $emptyPath
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    $started = $false
    try {
        $started = $process.Start()
        Assert-Check $started 'process_start_failed'
        return [PSCustomObject]@{
            Process = $process
            Reads = @{
                Out = $process.StandardOutput.ReadLineAsync()
                Err = $process.StandardError.ReadLineAsync()
            }
            Records = [Collections.Generic.List[object]]::new()
        }
    } catch {
        # Ownership begins at Start, including failures while initializing readers.
        if ($started) {
            try {
                if (-not $process.HasExited) {
                    $process.Kill()
                    [void]$process.WaitForExit(5000)
                }
            } catch { }
        }
        $process.Dispose()
        throw
    }
}

# Keep exactly one read task per pipe; a timeout never leaves competing readers.
function Pump-Events($Child) {
    foreach ($channel in @('Out', 'Err')) {
        $task = $Child.Reads[$channel]
        if ($null -eq $task -or -not $task.IsCompleted) { continue }
        $line = $task.GetAwaiter().GetResult()
        if ($null -eq $line) { $Child.Reads[$channel] = $null; continue }
        $reader = if ($channel -eq 'Out') { $Child.Process.StandardOutput } else { $Child.Process.StandardError }
        $Child.Reads[$channel] = $reader.ReadLineAsync()
        $record = $null
        if ($line -cmatch '^listen (http://127\.0\.0\.1:[0-9]{1,5}/)$') {
            $url = $Matches[1]
            [void](Assert-OwnedUri $url)
            $record = [PSCustomObject]@{ event = 'server-ready'; url = $url }
        } elseif ($line.Length -lt 1024 -and $line.StartsWith('{')) {
            $candidate = $null
            try { $candidate = ConvertFrom-Json -InputObject $line } catch { }
            $eventName = Read-Property $candidate 'event'
            if ($eventName -isnot [string]) { continue }
            switch ($eventName) {
                'server-ready' {
                    $url = Read-Property $candidate 'url'
                    Assert-Check ($url -is [string]) 'invalid_ready_event'
                    [void](Assert-OwnedUri $url)
                    $record = [PSCustomObject]@{ event = 'server-ready'; url = $url }
                }
                'webview-ready' {
                    $record = [PSCustomObject]@{ event = 'webview-ready' }
                    foreach ($key in @('foundation', 'health', 'noticeVisible', 'terminalAvailable')) {
                        $value = Read-Property $candidate $key
                        Add-Member -InputObject $record -NotePropertyName $key -NotePropertyValue ($value -is [bool] -and $value)
                    }
                }
                { $_ -in @('window-ready', 'status-visible', 'webview-timeout') } {
                    $record = [PSCustomObject]@{ event = $eventName }
                }
            }
        }
        if ($null -ne $record) {
            Assert-Check ($Child.Records.Count -lt 64) 'too_many_events'
            $Child.Records.Add($record)
        }
    }
}

function Wait-Event($Child, [string]$Expected, [int]$TimeoutSeconds = 30) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        Pump-Events $Child
        foreach ($record in $Child.Records) {
            Assert-Check ($record.event -ne 'webview-timeout') 'webview_timeout'
            if ($record.event -eq $Expected) { return $record }
        }
        Assert-Check (-not ($Child.Process.HasExited -and $null -eq $Child.Reads.Out -and $null -eq $Child.Reads.Err)) 'process_exited_before_event'
        Start-Sleep -Milliseconds 20
    }
    Assert-Check $false 'event_timeout'
}

function Assert-ListenerClosed([string]$Url) {
    $uri = Assert-OwnedUri $Url
    $client = [Net.Sockets.TcpClient]::new()
    $refused = $false
    try {
        $task = $client.ConnectAsync($uri.Host, $uri.Port)
        # A timeout is inconclusive; only an explicit refusal proves closure.
        if ($task.Wait(5000)) { $refused = $false }
    } catch {
        $cause = $_.Exception.GetBaseException()
        $refused = $cause -is [Net.Sockets.SocketException] -and $cause.SocketErrorCode -eq [Net.Sockets.SocketError]::ConnectionRefused
    } finally { $client.Dispose() }
    Assert-Check $refused 'listener_closure_not_confirmed'
}

# HTTP/1.0 and raw paths prevent client URI normalization from hiding traversal.
function Invoke-OwnedRequest([string]$Url, [string]$Path, [string]$Method = 'GET', [switch]$SameOrigin) {
    $uri = Assert-OwnedUri $Url
    Assert-Check ($Path.StartsWith('/') -and -not $Path.Contains("`r") -and -not $Path.Contains("`n")) 'invalid_request_path'
    Assert-Check ($Method -in @('GET', 'HEAD', 'POST')) 'invalid_request_method'
    $client = [Net.Sockets.TcpClient]::new()
    $memory = [IO.MemoryStream]::new()
    try {
        Assert-Check ($client.ConnectAsync($uri.Host, $uri.Port).Wait(3000)) 'http_connect_timeout'
        $stream = $client.GetStream()
        $stream.ReadTimeout = 3000
        $stream.WriteTimeout = 3000
        $origin = if ($SameOrigin) { "Origin: http://$($uri.Authority)`r`n" } else { '' }
        $request = [Text.Encoding]::ASCII.GetBytes("$Method $Path HTTP/1.0`r`nHost: $($uri.Authority)`r`n${origin}Connection: close`r`n`r`n")
        $stream.Write($request, 0, $request.Length)
        $buffer = New-Object byte[] 8192
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            Assert-Check ($clock.Elapsed.TotalSeconds -lt 10) 'http_response_timeout'
            $count = $stream.Read($buffer, 0, $buffer.Length)
            if ($count -eq 0) { break }
            Assert-Check ($memory.Length + $count -le 32 * 1024 * 1024) 'http_response_limit'
            $memory.Write($buffer, 0, $count)
        }
        $bytes = $memory.ToArray()
        $split = -1
        for ($index = 0; $index -le $bytes.Length - 4; $index++) {
            if ($bytes[$index] -eq 13 -and $bytes[$index + 1] -eq 10 -and $bytes[$index + 2] -eq 13 -and $bytes[$index + 3] -eq 10) { $split = $index; break }
        }
        Assert-Check ($split -ge 0 -and $split -le 65536) 'invalid_http_headers'
        $lines = [Text.Encoding]::ASCII.GetString($bytes, 0, $split) -split "`r`n"
        Assert-Check ($lines[0] -match '^HTTP/1\.[01] ([0-9]{3}) ') 'invalid_http_status'
        $status = [int]$Matches[1]
        $headers = @{}
        foreach ($line in $lines | Select-Object -Skip 1) {
            $colon = $line.IndexOf(':')
            Assert-Check ($colon -gt 0) 'invalid_http_headers'
            $headers[$line.Substring(0, $colon).ToLowerInvariant()] = $line.Substring($colon + 1).Trim()
        }
        Assert-Check (-not $headers.ContainsKey('transfer-encoding')) 'unexpected_http_transfer_encoding'
        $body = New-Object byte[] ($bytes.Length - $split - 4)
        [Array]::Copy($bytes, $split + 4, $body, 0, $body.Length)
        return [PSCustomObject]@{ Status = $status; Headers = $headers; Body = $body }
    } finally {
        $memory.Dispose()
        $client.Dispose()
    }
}

function Read-JsonResponse($Response, [int]$Status) {
    Assert-Check ($Response.Status -eq $Status) 'http_status_mismatch'
    Assert-Check ($Response.Headers.ContainsKey('content-type') -and $Response.Headers['content-type'] -eq 'application/json') 'json_content_type_mismatch'
    return ConvertFrom-Json -InputObject ([Text.Encoding]::UTF8.GetString($Response.Body))
}

function Assert-Keys($Value, [string[]]$Keys) {
    $actual = @($Value.PSObject.Properties | ForEach-Object { $_.Name } | Sort-Object)
    Assert-Check (($actual -join '|') -ceq (($Keys | Sort-Object) -join '|')) 'json_shape_mismatch'
}

# Probe and health booleans/containers must not accept singleton arrays or truthy values.
function Assert-Health($Value) {
    Assert-Check ($Value -is [PSCustomObject]) 'health_shape_mismatch'
    Assert-Keys $Value @('status')
    $status = Read-Property $Value 'status'
    Assert-Check ($status -is [string] -and $status -ceq 'ok') 'health_shape_mismatch'
}

function Verify-Http([string]$Url) {
    $health = Read-JsonResponse (Invoke-OwnedRequest $Url '/healthz') 200
    Assert-Health $health
    $rootResponse = Invoke-OwnedRequest $Url '/'
    Assert-Check ($rootResponse.Status -eq 200 -and $rootResponse.Headers['content-type'].StartsWith('text/html') -and $rootResponse.Headers['cache-control'] -eq 'no-cache') 'html_contract_mismatch'
    $html = [Text.Encoding]::UTF8.GetString($rootResponse.Body)
    Assert-Check ($html.Contains('id="foundation"')) 'foundation_root_missing'
    $scriptPattern = @'
<script\b[^>]*\bsrc\s*=\s*["']([^"']+)["']
'@
    $linkPattern = @'
<link\b[^>]*>
'@
    $relPattern = @'
\brel\s*=\s*["']stylesheet["']
'@
    $hrefPattern = @'
\bhref\s*=\s*["']([^"']+)["']
'@
    $paths = [Collections.Generic.List[string]]::new()
    foreach ($match in [Regex]::Matches($html, $scriptPattern, [Text.RegularExpressions.RegexOptions]::IgnoreCase)) { $paths.Add($match.Groups[1].Value) }
    foreach ($match in [Regex]::Matches($html, $linkPattern, [Text.RegularExpressions.RegexOptions]::IgnoreCase)) {
        if ([Regex]::IsMatch($match.Value, $relPattern, [Text.RegularExpressions.RegexOptions]::IgnoreCase)) {
            $href = [Regex]::Match($match.Value, $hrefPattern, [Text.RegularExpressions.RegexOptions]::IgnoreCase)
            Assert-Check ($href.Success) 'stylesheet_reference_missing'
            $paths.Add($href.Groups[1].Value)
        }
    }
    Assert-Check ($paths.Count -gt 0) 'foundation_assets_missing'
    foreach ($path in $paths) {
        Assert-Check ($path.StartsWith('/assets/')) 'unexpected_asset_origin'
        $asset = Invoke-OwnedRequest $Url $path
        Assert-Check ($asset.Status -eq 200 -and $asset.Body.Length -gt 0 -and $asset.Headers['content-type'] -notlike 'text/html*') 'asset_contract_mismatch'
    }
    foreach ($item in @(
        @{ Method = 'GET'; Path = '/api/unknown'; Status = 404 },
        @{ Method = 'POST'; Path = '/api/systems'; Status = 404 },
        @{ Method = 'GET'; Path = '/api/me'; Status = 404 },
        @{ Method = 'GET'; Path = '/api/systems'; Status = 404 },
        @{ Method = 'GET'; Path = '/api/sessions-config'; Status = 404 },
        @{ Method = 'GET'; Path = '/api/version'; Status = 404 },
        @{ Method = 'GET'; Path = '/ws'; Status = 501 },
        @{ Method = 'GET'; Path = '/assets/missing.js'; Status = 404 },
        @{ Method = 'GET'; Path = '/assets/%2e%2e/.env'; Status = 400 }
    )) {
        $value = Read-JsonResponse (Invoke-OwnedRequest $Url $item.Path $item.Method -SameOrigin:($item.Method -eq 'POST')) $item.Status
        Assert-Check ((Read-Property $value 'error') -is [string]) 'error_shape_mismatch'
    }
    $denied = Read-JsonResponse (Invoke-OwnedRequest $Url '/api/systems' 'POST') 403
    Assert-Check ($denied.code -eq 'FORBIDDEN') 'api_origin_boundary_mismatch'
}

function Wait-OwnedExit($Child, [bool]$Normal) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not $Child.Process.HasExited -and $clock.Elapsed.TotalSeconds -lt 8) {
        Pump-Events $Child
        Start-Sleep -Milliseconds 20
    }
    Assert-Check $Child.Process.HasExited 'process_exit_timeout'
    if ($Normal) { Assert-Check ($Child.Process.ExitCode -eq 0) 'nonzero_gui_exit' }
    # Drain already-completed records before testing every published owned URL.
    $drain = [Diagnostics.Stopwatch]::StartNew()
    while (($null -ne $Child.Reads.Out -or $null -ne $Child.Reads.Err) -and $drain.Elapsed.TotalSeconds -lt 1) {
        Pump-Events $Child
        Start-Sleep -Milliseconds 10
    }
    foreach ($record in $Child.Records) {
        if ($record.event -eq 'server-ready') { Assert-ListenerClosed $record.url }
    }
}

function Close-OwnedWindow($Child) {
    Assert-Check (-not $Child.Process.HasExited) 'gui_exited_before_close'
    $Child.Process.Refresh()
    Assert-Check ($Child.Process.CloseMainWindow()) 'window_close_failed'
    Wait-OwnedExit $Child $true
}

function Dispose-OwnedProcess($Child) {
    if ($null -eq $Child) { return }
    try {
        if (-not $Child.Process.HasExited) {
            $Child.Process.Kill()
            [void]$Child.Process.WaitForExit(5000)
        }
    } finally {
        $Child.Process.StandardOutput.Close()
        $Child.Process.StandardError.Close()
        foreach ($task in @($Child.Reads.Out, $Child.Reads.Err)) {
            if ($null -ne $task) { try { [void]$task.Wait(1000) } catch { } }
        }
        $Child.Process.Dispose()
    }
}

function Write-Result([string]$Scenario, [string]$StopKind, [bool]$SettingsOpened) {
    [Console]::Out.WriteLine((@{ scenario = $Scenario; native_windows = $true; no_node_path = $true; stop = $StopKind; settings_opened = $SettingsOpened } | ConvertTo-Json -Compress))
}

$scratch = $null
try {
    Assert-Check ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) 'windows_required'
    $BinaryRoot = [IO.Path]::GetFullPath($BinaryRoot)
    $WebRoot = [IO.Path]::GetFullPath($WebRoot)
    $serverBinary = Join-Path $BinaryRoot 'ts5250-server.exe'
    $desktopBinary = Join-Path $BinaryRoot 'ts5250-desktop.exe'
    Assert-Check ([IO.File]::Exists($serverBinary) -and [IO.File]::Exists($desktopBinary)) 'binaries_missing'
    Assert-Check ([IO.File]::Exists((Join-Path $WebRoot 'index.html'))) 'web_root_missing'
    $ownedRoot = Join-Path ([IO.Path]::GetTempPath()) ('ts5250-settings-smoke-' + [Guid]::NewGuid().ToString('N'))
    Assert-Check (-not (Test-Path -LiteralPath $ownedRoot)) 'state_fixture_exists'
    $scratch = [IO.Directory]::CreateDirectory($ownedRoot).FullName
    $script:Stage = 'standalone'
    $child = $null
    try {
        $state = Join-Path $scratch 'server-state'
        $child = Start-OwnedProcess $serverBinary @('--web-root', $WebRoot, '--state-dir', $state)
        $ready = Wait-Event $child 'server-ready'
        Assert-Check ([IO.File]::Exists((Join-Path $state 'settings.lock'))) 'state_not_opened'
        Verify-Http $ready.url
        # Windows Kill is a forced stop, not evidence of graceful Ctrl+C handling.
        $child.Process.Kill()
        Wait-OwnedExit $child $false
        Write-Result 'standalone' 'forced' $true
    } finally { Dispose-OwnedProcess $child }

    foreach ($mode in @('native-close', 'window-close', 'early-close', 'missing-assets')) {
        $script:Stage = $mode
        $child = $null
        try {
            $assets = $WebRoot
            if ($mode -eq 'missing-assets') {
                $assets = Join-Path ([IO.Path]::GetTempPath()) ('ts5250-missing-' + [Guid]::NewGuid().ToString('N'))
                Assert-Check (-not [IO.Directory]::Exists($assets) -and -not [IO.File]::Exists($assets)) 'missing_asset_fixture_exists'
            }
            $nativeArguments = @('--web-root', $assets, '--smoke-test')
            $usesSettings = $mode -in @('native-close', 'window-close')
            if ($usesSettings) {
                $state = Join-Path $scratch $mode
                $nativeArguments += @('--state-dir', $state)
            }
            if ($mode -eq 'window-close') { $nativeArguments += '--smoke-close' }
            $child = Start-OwnedProcess $desktopBinary $nativeArguments
            if ($mode -eq 'early-close') {
                [void](Wait-Event $child 'window-ready')
                Close-OwnedWindow $child
            } elseif ($mode -eq 'missing-assets') {
                [void](Wait-Event $child 'status-visible')
                Close-OwnedWindow $child
            } else {
                $ready = Wait-Event $child 'server-ready'
                Assert-Check ([IO.File]::Exists((Join-Path $state 'settings.lock'))) 'state_not_opened'
                if ($mode -eq 'native-close') { Verify-Http $ready.url }
                $rendered = Wait-Event $child 'webview-ready'
                Assert-Check ($rendered.foundation -and $rendered.health -and $rendered.noticeVisible -and $rendered.terminalAvailable) 'initial_render_mismatch'
                if ($mode -eq 'window-close') { Wait-OwnedExit $child $true } else { Close-OwnedWindow $child }
            }
            Write-Result $mode 'normal' $usesSettings
        } finally { Dispose-OwnedProcess $child }
    }
} catch {
    [Console]::Error.WriteLine((@{ event = 'smoke-failed'; scenario = $script:Stage; reason = $script:FailureCode } | ConvertTo-Json -Compress))
    exit 1
} finally {
    if ($null -ne $scratch) { [IO.Directory]::Delete($scratch, $true) }
}
