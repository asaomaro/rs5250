param(
    [Alias("Prefix")]
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "rs5250\bin"),
    [string]$StateDir = (Join-Path $env:LOCALAPPDATA "rs5250"),
    [switch]$NoPath,
    [switch]$NoShortcuts,
    [switch]$DesktopShortcuts
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$binSrc = Join-Path $scriptDir "bin"
$webSrc = Join-Path $scriptDir "share\web"
if (-not (Test-Path $binSrc)) {
    throw "bin directory not found next to install.ps1"
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
New-Item -ItemType Directory -Force -Path $StateDir | Out-Null

# Stop running local binaries if present so overwrite succeeds cleanly.
foreach ($procName in @("rs5250-desktop", "rs5250-server")) {
    Get-Process -Name $procName -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 300

$installed = @()
Get-ChildItem -Path $binSrc -Filter "*.exe" -File | ForEach-Object {
    $dst = Join-Path $InstallDir $_.Name
    Copy-Item -Force -Path $_.FullName -Destination $dst
    $installed += $_.Name
}

if ($installed.Count -eq 0) {
    throw "No .exe files found in $binSrc"
}

$webDst = $null
if (Test-Path $webSrc) {
    $trimmedInstall = $InstallDir.TrimEnd('\', '/')
    if ((Split-Path -Leaf $trimmedInstall) -ieq "bin") {
        $shareBase = Split-Path -Parent $trimmedInstall
    } else {
        $shareBase = $trimmedInstall
    }
    $webDst = Join-Path $shareBase "share\web"
    if (Test-Path $webDst) {
        Remove-Item -LiteralPath $webDst -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $webDst) | Out-Null
    Copy-Item -Recurse -Force -Path $webSrc -Destination $webDst
}

if (-not $NoPath) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $parts = @()
    if ($userPath) {
        $parts = $userPath -split ';' | Where-Object { $_ -and $_.Trim() -ne '' }
    }
    $already = $parts | Where-Object { $_.TrimEnd('\') -ieq $InstallDir.TrimEnd('\') }
    if (-not $already) {
        $newPath = (($parts + $InstallDir) -join ';')
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        Write-Host "Added to User PATH: $InstallDir (reopen PowerShell to apply)"
    }
}

function New-Rs5250Shortcut {
    param(
        [string]$ShortcutPath,
        [string]$TargetExe,
        [string]$Arguments = "",
        [string]$Description,
        [int]$WindowStyle = 1
    )
    $wsh = New-Object -ComObject WScript.Shell
    $sc = $wsh.CreateShortcut($ShortcutPath)
    $sc.TargetPath = $TargetExe
    $sc.Arguments = $Arguments
    $sc.WorkingDirectory = $env:USERPROFILE
    $sc.IconLocation = "$TargetExe,0"
    $sc.Description = $Description
    $sc.WindowStyle = $WindowStyle
    $sc.Save()
}

$desktopExe = Join-Path $InstallDir "rs5250-desktop.exe"
if (-not $NoShortcuts -and (Test-Path $desktopExe)) {
    $startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\rs5250"
    New-Item -ItemType Directory -Force -Path $startMenuDir | Out-Null
    New-Rs5250Shortcut -ShortcutPath (Join-Path $startMenuDir "rs5250.lnk") `
        -TargetExe $desktopExe -Description "rs5250 (IBM i 5250 Desktop)" -WindowStyle 1
    Write-Host "Created Start Menu shortcut: $startMenuDir"

    if ($DesktopShortcuts) {
        $desktopDir = [Environment]::GetFolderPath("Desktop")
        New-Rs5250Shortcut -ShortcutPath (Join-Path $desktopDir "rs5250.lnk") `
            -TargetExe $desktopExe -Description "rs5250 (IBM i 5250 Desktop)" -WindowStyle 1
        Write-Host "Created Desktop shortcut: $desktopDir"
    }
}

Write-Host "Installed: $($installed -join ', ') -> $InstallDir"
if ($webDst) {
    Write-Host "Web assets: $webDst"
}
Write-Host "State dir: $StateDir"
Write-Host ""
Write-Host "Quick start:"
if ($installed -contains "rs5250-desktop.exe") {
    Write-Host "  rs5250-desktop                              # Launch desktop app (GUI)"
}
if ($installed -contains "rs5250-server.exe") {
    Write-Host "  rs5250-server --port 8080                   # Start local HTTP/WebSocket server"
    Write-Host "  rs5250-server tui --session <id>            # Open Terminal UI"
    Write-Host "  rs5250-server mcp-stdio                     # Start MCP stdio server"
}
