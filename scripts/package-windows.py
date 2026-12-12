#!/usr/bin/env python3
"""Build a relocatable Windows x86_64 distribution zip archive for rs5250.

Uses Python 3 standard library only (no Node.js dependency).
Embeds Windows PowerShell install.ps1 and uninstall.ps1 with fail-closed SHA-256 verification,
staging, backup/rollback on mid-swap failure, and strict -Prefix / --state-dir separation.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import zipfile
from pathlib import Path

VERSION_RE = re.compile(r"\A[A-Za-z0-9][A-Za-z0-9._-]{0,63}\Z")

INSTALL_PS1 = r"""param(
  [Parameter(Mandatory = $true)]
  [string]$Prefix
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Fail([string]$Message, [int]$Code = 1) {
  [Console]::Error.WriteLine("error: $Message")
  exit $Code
}

if ([string]::IsNullOrWhiteSpace($Prefix) -or -not [System.IO.Path]::IsPathRooted($Prefix)) {
  Fail "usage: install.ps1 -Prefix <absolute-dir>" 2
}

$Prefix = $Prefix.TrimEnd('\', '/')
if ([string]::IsNullOrWhiteSpace($Prefix) -or $Prefix -match '^[A-Za-z]:$') {
  Fail "refusing to install into drive root: $Prefix" 2
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ManifestPath = Join-Path $ScriptDir "MANIFEST.sha256"

if (-not (Test-Path -LiteralPath $ManifestPath -PathType Leaf)) {
  Fail "MANIFEST.sha256 is missing"
}

$Lines = [System.IO.File]::ReadAllLines($ManifestPath, [System.Text.Encoding]::UTF8)
if ($Lines.Length -eq 0) {
  Fail "MANIFEST.sha256 is empty"
}

function Parse-And-ValidateManifest([string[]]$ManifestLines, [bool]$RequireAll) {
  $entries = New-Object System.Collections.Generic.List[object]
  $hasServer = $false
  $hasDesktop = $false
  $hasIndex = $false
  $hasVersion = $false
  $hasReqDoc = $false
  $hasUninstall = $false

  foreach ($line in $ManifestLines) {
    if ([string]::IsNullOrEmpty($line)) {
      Fail "empty line in MANIFEST.sha256"
    }
    if ($line -notmatch '^([0-9a-fA-F]{64})  (.+)$') {
      Fail "malformed MANIFEST.sha256 entry"
    }
    $hash = $Matches[1].ToLowerInvariant()
    $rel = $Matches[2]
    if ($rel.StartsWith('/') -or $rel.EndsWith('/') -or $rel.Contains('\')) {
      Fail "unsafe path in MANIFEST.sha256: $rel"
    }
    $segs = $rel.Split('/')
    foreach ($seg in $segs) {
      if ([string]::IsNullOrEmpty($seg) -or $seg -eq '.' -or $seg -eq '..') {
        Fail "unsafe path segment in MANIFEST.sha256: $rel"
      }
    }
    switch -Wildcard ($rel) {
      "bin/ts5250-server.exe" { $hasServer = $true }
      "bin/ts5250-desktop.exe" { $hasDesktop = $true }
      "share/web/index.html" { $hasIndex = $true }
      "share/web/*" { }
      "VERSION" { $hasVersion = $true }
      "RUNTIME-REQUIREMENTS.md" { $hasReqDoc = $true }
      "uninstall.ps1" { $hasUninstall = $true }
      default { Fail "unmanaged path in MANIFEST.sha256: $rel" }
    }
    $entries.Add([pscustomobject]@{ Hash = $hash; Rel = $rel; WinRel = ($rel -replace '/', '\') })
  }

  if ($RequireAll) {
    if (-not ($hasServer -and $hasDesktop -and $hasIndex -and $hasVersion -and $hasReqDoc -and $hasUninstall)) {
      Fail "MANIFEST.sha256 is missing required payload entries"
    }
  }
  return ,$entries
}

function Verify-PayloadHashes([string]$BaseDir, $Entries) {
  foreach ($entry in $Entries) {
    $full = Join-Path $BaseDir $entry.WinRel
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
      return $false
    }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $full).Hash.ToLowerInvariant()
    if ($actual -ne $entry.Hash) {
      return $false
    }
  }
  return $true
}

# Step 1: Validate manifest and verify SHA-256 of every source file before touching $Prefix.
$Entries = Parse-And-ValidateManifest -ManifestLines $Lines -RequireAll $true
if (-not (Verify-PayloadHashes -BaseDir $ScriptDir -Entries $Entries)) {
  Fail "payload SHA-256 verification failed"
}

# Step 2: Create $Prefix and staging directory (fail-closed before modifying existing install).
$Stage = Join-Path $Prefix ".rs5250-stage.$PID"
$Backup = Join-Path $Prefix ".rs5250-backup.$PID"

try {
  if (-not (Test-Path -LiteralPath $Prefix)) {
    New-Item -ItemType Directory -Path $Prefix -Force | Out-Null
  }
  New-Item -ItemType Directory -Path $Stage -ErrorAction Stop | Out-Null
} catch {
  Fail "prefix directory is not writable: $Prefix ($($_.Exception.Message))"
}

try {
  foreach ($entry in $Entries) {
    $src = Join-Path $ScriptDir $entry.WinRel
    $dst = Join-Path $Stage $entry.WinRel
    $dstDir = Split-Path -Parent $dst
    if (-not (Test-Path -LiteralPath $dstDir)) {
      New-Item -ItemType Directory -Path $dstDir -Force | Out-Null
    }
    Copy-Item -LiteralPath $src -Destination $dst -Force
  }
  Copy-Item -LiteralPath $ManifestPath -Destination (Join-Path $Stage "MANIFEST.sha256") -Force
} catch {
  Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue
  Fail "failed to populate staging directory: $($_.Exception.Message)"
}

# Step 3: Prepare parent directories and backup, then swap with rollback on any error.
try {
  foreach ($d in @(
    (Join-Path $Prefix "bin"),
    (Join-Path $Prefix "share"),
    (Join-Path $Backup "bin"),
    (Join-Path $Backup "share")
  )) {
    if (-not (Test-Path -LiteralPath $d)) {
      New-Item -ItemType Directory -Path $d -Force | Out-Null
    }
  }
} catch {
  Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $Backup -Recurse -Force -ErrorAction SilentlyContinue
  Fail "failed to prepare install directories: $($_.Exception.Message)"
}

$SwapItems = @(
  "VERSION",
  "RUNTIME-REQUIREMENTS.md",
  "MANIFEST.sha256",
  "uninstall.ps1",
  "share\web",
  "bin\ts5250-server.exe",
  "bin\ts5250-desktop.exe"
)

$BackedUp = New-Object System.Collections.Generic.HashSet[string]
$Swapped = New-Object System.Collections.Generic.HashSet[string]

function Invoke-Rollback {
  for ($i = $SwapItems.Length - 1; $i -ge 0; $i--) {
    $item = $SwapItems[$i]
    $dst = Join-Path $Prefix $item
    $bak = Join-Path $Backup $item
    try {
      if ($BackedUp.Contains($item) -and (Test-Path -LiteralPath $bak)) {
        if (Test-Path -LiteralPath $dst) {
          Remove-Item -LiteralPath $dst -Recurse -Force -ErrorAction SilentlyContinue
        }
        Move-Item -LiteralPath $bak -Destination $dst -Force
      } elseif ($Swapped.Contains($item) -and (Test-Path -LiteralPath $dst)) {
        Remove-Item -LiteralPath $dst -Recurse -Force -ErrorAction SilentlyContinue
      }
    } catch {
      # Best-effort restore for remaining items
    }
  }
  Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $Backup -Recurse -Force -ErrorAction SilentlyContinue
}

try {
  foreach ($item in $SwapItems) {
    $dst = Join-Path $Prefix $item
    $bak = Join-Path $Backup $item
    $src = Join-Path $Stage $item
    if (Test-Path -LiteralPath $dst) {
      Move-Item -LiteralPath $dst -Destination $bak -Force
      [void]$BackedUp.Add($item)
    }
    Move-Item -LiteralPath $src -Destination $dst -Force
    [void]$Swapped.Add($item)
  }

  if (-not (Verify-PayloadHashes -BaseDir $Prefix -Entries $Entries)) {
    throw "post-install SHA-256 verification failed"
  }
} catch {
  $msg = $_.Exception.Message
  Invoke-Rollback
  Fail "failed to switch installed files; rolled back previous version: $msg"
}

Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $Backup -Recurse -Force -ErrorAction SilentlyContinue
exit 0
"""

UNINSTALL_PS1 = r"""param(
  [Parameter(Mandatory = $true)]
  [string]$Prefix
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Fail([string]$Message, [int]$Code = 1) {
  [Console]::Error.WriteLine("error: $Message")
  exit $Code
}

if ([string]::IsNullOrWhiteSpace($Prefix) -or -not [System.IO.Path]::IsPathRooted($Prefix)) {
  Fail "usage: uninstall.ps1 -Prefix <absolute-dir>" 2
}

$Prefix = $Prefix.TrimEnd('\', '/')
if ([string]::IsNullOrWhiteSpace($Prefix) -or $Prefix -match '^[A-Za-z]:$') {
  Fail "refusing to uninstall from drive root: $Prefix" 2
}

$ManifestPath = Join-Path $Prefix "MANIFEST.sha256"
if (-not (Test-Path -LiteralPath $ManifestPath -PathType Leaf)) {
  Fail "MANIFEST.sha256 not found under prefix: $Prefix"
}

$Lines = [System.IO.File]::ReadAllLines($ManifestPath, [System.Text.Encoding]::UTF8)
if ($Lines.Length -eq 0) {
  Fail "MANIFEST.sha256 is empty"
}

$WinRels = New-Object System.Collections.Generic.List[string]
foreach ($line in $Lines) {
  if ([string]::IsNullOrEmpty($line)) {
    Fail "empty line in MANIFEST.sha256"
  }
  if ($line -notmatch '^([0-9a-fA-F]{64})  (.+)$') {
    Fail "malformed MANIFEST.sha256 entry"
  }
  $rel = $Matches[2]
  if ($rel.StartsWith('/') -or $rel.EndsWith('/') -or $rel.Contains('\')) {
    Fail "unsafe path in MANIFEST.sha256: $rel"
  }
  foreach ($seg in $rel.Split('/')) {
    if ([string]::IsNullOrEmpty($seg) -or $seg -eq '.' -or $seg -eq '..') {
      Fail "unsafe path segment in MANIFEST.sha256: $rel"
    }
  }
  switch -Wildcard ($rel) {
    "bin/ts5250-server.exe" { }
    "bin/ts5250-desktop.exe" { }
    "share/web/*" { }
    "VERSION" { }
    "RUNTIME-REQUIREMENTS.md" { }
    "uninstall.ps1" { }
    default { Fail "unmanaged path in MANIFEST.sha256: $rel" }
  }
  $WinRels.Add(($rel -replace '/', '\'))
}

# Delete only manifest-listed files and MANIFEST.sha256 itself.
$DirSet = New-Object System.Collections.Generic.HashSet[string]([System.StringComparer]::OrdinalIgnoreCase)
foreach ($wrel in $WinRels) {
  $full = Join-Path $Prefix $wrel
  if (Test-Path -LiteralPath $full -PathType Leaf) {
    Remove-Item -LiteralPath $full -Force
  }
  $parent = Split-Path -Parent $wrel
  while (-not [string]::IsNullOrEmpty($parent)) {
    [void]$DirSet.Add($parent)
    $parent = Split-Path -Parent $parent
  }
}

Remove-Item -LiteralPath $ManifestPath -Force

# Remove empty directories deepest-first only (preserves unrelated files and --state-dir).
$SortedDirs = @($DirSet) | Sort-Object -Property Length -Descending
foreach ($d in $SortedDirs) {
  $dp = Join-Path $Prefix $d
  if (Test-Path -LiteralPath $dp -PathType Container) {
    if (@([System.IO.Directory]::GetFileSystemEntries($dp)).Length -eq 0) {
      [System.IO.Directory]::Delete($dp, $false)
    }
  }
}

if (Test-Path -LiteralPath $Prefix -PathType Container) {
  if (@([System.IO.Directory]::GetFileSystemEntries($Prefix)).Length -eq 0) {
    [System.IO.Directory]::Delete($Prefix, $false)
  }
}

exit 0
"""


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def collect_web_files(web_root: Path) -> list[tuple[str, bytes]]:
    if web_root.is_symlink() or not web_root.is_dir():
        raise ValueError(f"web-root must be a non-symlink directory: {web_root}")
    items: list[tuple[str, bytes]] = []
    for root, dirs, files in os.walk(web_root, followlinks=False):
        root_path = Path(root)
        dirs.sort()
        files.sort()
        for d in dirs:
            if "\n" in d or "\r" in d or "\\" in d:
                raise ValueError(f"unsafe directory name in web-root: {d!r}")
            dp = root_path / d
            if dp.is_symlink():
                raise ValueError(f"symlink not allowed in web-root: {dp}")
        for f in files:
            if "\n" in f or "\r" in f or "\\" in f:
                raise ValueError(f"unsafe file name in web-root: {f!r}")
            fp = root_path / f
            if fp.is_symlink():
                raise ValueError(f"symlink not allowed in web-root: {fp}")
            if not fp.is_file():
                raise ValueError(f"non-regular file in web-root: {fp}")
            rel = fp.relative_to(web_root).as_posix()
            items.append((f"share/web/{rel}", fp.read_bytes()))
    if not any(rel == "share/web/index.html" for rel, _ in items):
        raise ValueError(f"web-root is missing index.html: {web_root}")
    return items


def read_regular_file(path: Path, label: str) -> bytes:
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"{label} must be a regular file: {path}")
    return path.read_bytes()


def build_zip(
    *,
    version: str,
    server_bin: Path,
    desktop_bin: Path,
    web_root: Path,
    requirements_doc: Path,
    output: Path,
) -> dict[str, object]:
    if not VERSION_RE.fullmatch(version) or ".." in version:
        raise ValueError(f"invalid version string: {version!r}")

    server_bytes = read_regular_file(server_bin, "server-bin")
    desktop_bytes = read_regular_file(desktop_bin, "desktop-bin")
    reqdoc_bytes = read_regular_file(requirements_doc, "requirements-doc")
    web_items = collect_web_files(web_root)

    payload: list[tuple[str, bytes]] = [
        ("bin/ts5250-server.exe", server_bytes),
        ("bin/ts5250-desktop.exe", desktop_bytes),
        ("VERSION", f"{version}\n".encode("utf-8")),
        ("RUNTIME-REQUIREMENTS.md", reqdoc_bytes),
        ("uninstall.ps1", UNINSTALL_PS1.encode("utf-8")),
    ]
    for rel, data in web_items:
        payload.append((rel, data))

    payload.sort(key=lambda item: item[0])

    manifest_lines = [f"{sha256_bytes(data)}  {rel}" for rel, data in payload]
    manifest_bytes = ("\n".join(manifest_lines) + "\n").encode("utf-8")

    archive_entries: list[tuple[str, bytes]] = list(payload)
    archive_entries.append(("install.ps1", INSTALL_PS1.encode("utf-8")))
    archive_entries.append(("MANIFEST.sha256", manifest_bytes))
    archive_entries.sort(key=lambda item: item[0])

    top_dir = f"rs5250-{version}-windows-x86_64"
    output.parent.mkdir(parents=True, exist_ok=True)
    tmp_output = output.parent / f".{output.name}.tmp.{os.getpid()}"

    try:
        with zipfile.ZipFile(tmp_output, mode="w", compression=zipfile.ZIP_DEFLATED) as zf:
            for rel, data in archive_entries:
                info = zipfile.ZipInfo(filename=f"{top_dir}/{rel}", date_time=(2026, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                zf.writestr(info, data)
        os.replace(tmp_output, output)
    except Exception:
        try:
            tmp_output.unlink(missing_ok=True)
        except OSError:
            pass
        raise

    return {
        "version": version,
        "output": str(output),
        "sha256": sha256_bytes(output.read_bytes()),
        "server_sha256": sha256_bytes(server_bytes),
        "desktop_sha256": sha256_bytes(desktop_bytes),
        "payload_count": len(payload),
        "archive_entry_count": len(archive_entries),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Package rs5250 Windows x86_64 distribution zip archive."
    )
    parser.add_argument("--version", required=True, help="Distribution version (e.g. 0.1.0)")
    parser.add_argument("--server-bin", required=True, help="Path to ts5250-server.exe")
    parser.add_argument("--desktop-bin", required=True, help="Path to ts5250-desktop.exe")
    parser.add_argument("--web-root", default="ui/dist", help="Path to built static web assets")
    parser.add_argument(
        "--requirements-doc",
        default="docs/reference/windows-distribution.md",
        help="Path to runtime requirements document",
    )
    parser.add_argument("--output", required=True, help="Output .zip path")
    args = parser.parse_args(argv)

    try:
        result = build_zip(
            version=args.version,
            server_bin=Path(args.server_bin),
            desktop_bin=Path(args.desktop_bin),
            web_root=Path(args.web_root),
            requirements_doc=Path(args.requirements_doc),
            output=Path(args.output),
        )
    except Exception as exc:
        print(f"package-windows error: {exc}", file=sys.stderr)
        return 1

    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
