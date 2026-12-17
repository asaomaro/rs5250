#!/usr/bin/env python3
"""Build a relocatable Linux x86_64 distribution tarball for rs5250.

Uses Python 3 standard library only (no Node.js dependency).
Embeds POSIX sh install.sh and uninstall.sh with fail-closed SHA-256 verification,
staging, backup/rollback on mid-swap failure, and strict --prefix / --state-dir separation.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import os
import re
import sys
import tarfile
from pathlib import Path

VERSION_RE = re.compile(r"\A[A-Za-z0-9][A-Za-z0-9._-]{0,63}\Z")

INSTALL_SH = r"""#!/bin/sh
set -eu

usage() {
  echo "usage: install.sh --prefix <absolute-dir>" >&2
  exit 2
}

PREFIX=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --prefix)
      [ "$#" -ge 2 ] || usage
      PREFIX="$2"
      shift 2
      ;;
    *)
      usage
      ;;
  esac
done

case "$PREFIX" in
  "") usage ;;
  /*) ;;
  *) usage ;;
esac

# Normalize trailing slashes (reject root '/')
while [ "${PREFIX%/}" != "$PREFIX" ]; do
  PREFIX="${PREFIX%/}"
done
[ -n "$PREFIX" ] || usage

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
MANIFEST="$SCRIPT_DIR/MANIFEST.sha256"

if [ ! -f "$MANIFEST" ] || [ ! -s "$MANIFEST" ]; then
  echo "error: MANIFEST.sha256 is missing or empty" >&2
  exit 1
fi

# Validate manifest format, path safety, and required payload entries before touching PREFIX.
HAS_SERVER=0
HAS_DESKTOP=0
HAS_INDEX=0
HAS_VERSION=0
HAS_REQDOC=0
HAS_UNINSTALL=0

while IFS= read -r line || [ -n "$line" ]; do
  [ -n "$line" ] || { echo "error: empty line in MANIFEST.sha256" >&2; exit 1; }
  hash="${line%%  *}"
  rel="${line#*  }"
  if [ "$hash" = "$line" ] || [ "${#hash}" -ne 64 ] || [ -z "$rel" ]; then
    echo "error: malformed MANIFEST.sha256 entry" >&2
    exit 1
  fi
  case "$hash" in
    *[!0123456789abcdefABCDEF]*)
      echo "error: invalid hash in MANIFEST.sha256" >&2
      exit 1
      ;;
  esac
  case "$rel" in
    /*|*/|*\\*|.|./*|*/./*|*/.|..|../*|*/../*|*/..)
      echo "error: unsafe path in MANIFEST.sha256: $rel" >&2
      exit 1
      ;;
  esac
  case "$rel" in
    bin/ts5250-server) HAS_SERVER=1 ;;
    bin/ts5250-desktop) HAS_DESKTOP=1 ;;
    share/web/index.html) HAS_INDEX=1 ;;
    share/web/*) ;;
    VERSION) HAS_VERSION=1 ;;
    RUNTIME-REQUIREMENTS.md) HAS_REQDOC=1 ;;
    uninstall.sh) HAS_UNINSTALL=1 ;;
    *)
      echo "error: unmanaged path in MANIFEST.sha256: $rel" >&2
      exit 1
      ;;
  esac
done < "$MANIFEST"

if [ "$HAS_SERVER" -ne 1 ] || [ "$HAS_DESKTOP" -ne 1 ] || [ "$HAS_INDEX" -ne 1 ] || \
   [ "$HAS_VERSION" -ne 1 ] || [ "$HAS_REQDOC" -ne 1 ] || [ "$HAS_UNINSTALL" -ne 1 ]; then
  echo "error: MANIFEST.sha256 is missing required payload entries" >&2
  exit 1
fi

verify_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -c MANIFEST.sha256 >/dev/null 2>&1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 -c MANIFEST.sha256 >/dev/null 2>&1
  else
    echo "error: neither sha256sum nor shasum is available" >&2
    return 1
  fi
}

if ! (cd "$SCRIPT_DIR" && verify_sha256); then
  echo "error: payload SHA-256 verification failed" >&2
  exit 1
fi

# Step 2: Create PREFIX and staging directory (fail-closed before modifying existing install).
if ! mkdir -p "$PREFIX" 2>/dev/null; then
  echo "error: cannot create prefix directory: $PREFIX" >&2
  exit 1
fi

STAGE="$PREFIX/.rs5250-stage.$$"
BACKUP="$PREFIX/.rs5250-backup.$$"

if ! mkdir "$STAGE" 2>/dev/null; then
  echo "error: prefix directory is not writable: $PREFIX" >&2
  exit 1
fi

cleanup_stage() {
  rm -rf "$STAGE" 2>/dev/null || true
}

stage_copy_all() {
  while IFS= read -r line || [ -n "$line" ]; do
    rel="${line#*  }"
    dest="$STAGE/$rel"
    dest_dir="$(dirname -- "$dest")"
    mkdir -p "$dest_dir" || return 1
    cp "$SCRIPT_DIR/$rel" "$dest" || return 1
    case "$rel" in
      bin/ts5250-server|bin/ts5250-desktop|uninstall.sh)
        chmod 0755 "$dest" || return 1
        ;;
      *)
        chmod 0644 "$dest" || return 1
        ;;
    esac
  done < "$MANIFEST"
  cp "$MANIFEST" "$STAGE/MANIFEST.sha256" || return 1
  chmod 0644 "$STAGE/MANIFEST.sha256" || return 1
}

if ! stage_copy_all; then
  cleanup_stage
  echo "error: failed to populate staging directory" >&2
  exit 1
fi

# Step 3: Prepare parent directories and backup, then swap with rollback on any error.
if ! mkdir -p "$PREFIX/bin" "$PREFIX/share" "$BACKUP/bin" "$BACKUP/share" 2>/dev/null; then
  rm -rf "$STAGE" "$BACKUP" 2>/dev/null || true
  echo "error: failed to prepare install directories" >&2
  exit 1
fi

rollback() {
  for item in VERSION RUNTIME-REQUIREMENTS.md MANIFEST.sha256 uninstall.sh share/web bin/ts5250-server bin/ts5250-desktop; do
    if [ -e "$BACKUP/$item" ] || [ -L "$BACKUP/$item" ]; then
      rm -rf "$PREFIX/$item" 2>/dev/null || true
      mv "$BACKUP/$item" "$PREFIX/$item" 2>/dev/null || true
    elif [ ! -e "$STAGE/$item" ] && [ ! -L "$STAGE/$item" ]; then
      # Newly installed item with no prior backup; remove it on rollback.
      rm -rf "$PREFIX/$item" 2>/dev/null || true
    fi
  done
  rm -rf "$STAGE" "$BACKUP" 2>/dev/null || true
}

swap_item() {
  item="$1"
  if [ -e "$PREFIX/$item" ] || [ -L "$PREFIX/$item" ]; then
    mv "$PREFIX/$item" "$BACKUP/$item" 2>/dev/null || return 1
  fi
  mv "$STAGE/$item" "$PREFIX/$item" 2>/dev/null || return 1
  return 0
}

for item in VERSION RUNTIME-REQUIREMENTS.md MANIFEST.sha256 uninstall.sh share/web bin/ts5250-server bin/ts5250-desktop; do
  if ! swap_item "$item"; then
    rollback
    echo "error: failed to switch installed files; rolled back previous version" >&2
    exit 1
  fi
done

if ! (cd "$PREFIX" && verify_sha256); then
  rollback
  echo "error: post-install verification failed; rolled back previous version" >&2
  exit 1
fi

rm -rf "$STAGE" "$BACKUP"

exit 0
"""

UNINSTALL_SH = r"""#!/bin/sh
set -eu

usage() {
  echo "usage: uninstall.sh --prefix <absolute-dir>" >&2
  exit 2
}

PREFIX=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --prefix)
      [ "$#" -ge 2 ] || usage
      PREFIX="$2"
      shift 2
      ;;
    *)
      usage
      ;;
  esac
done

case "$PREFIX" in
  "") usage ;;
  /*) ;;
  *) usage ;;
esac

while [ "${PREFIX%/}" != "$PREFIX" ]; do
  PREFIX="${PREFIX%/}"
done
[ -n "$PREFIX" ] || usage

MANIFEST="$PREFIX/MANIFEST.sha256"
if [ ! -f "$MANIFEST" ] || [ ! -s "$MANIFEST" ]; then
  echo "error: MANIFEST.sha256 not found under prefix: $PREFIX" >&2
  exit 1
fi

# Validate all manifest entries before deleting anything.
while IFS= read -r line || [ -n "$line" ]; do
  [ -n "$line" ] || { echo "error: empty line in MANIFEST.sha256" >&2; exit 1; }
  hash="${line%%  *}"
  rel="${line#*  }"
  if [ "$hash" = "$line" ] || [ "${#hash}" -ne 64 ] || [ -z "$rel" ]; then
    echo "error: malformed MANIFEST.sha256 entry" >&2
    exit 1
  fi
  case "$hash" in
    *[!0123456789abcdefABCDEF]*)
      echo "error: invalid hash in MANIFEST.sha256" >&2
      exit 1
      ;;
  esac
  case "$rel" in
    /*|*/|*\\*|.|./*|*/./*|*/.|..|../*|*/../*|*/..)
      echo "error: unsafe path in MANIFEST.sha256: $rel" >&2
      exit 1
      ;;
  esac
  case "$rel" in
    bin/ts5250-server|bin/ts5250-desktop|share/web/*|VERSION|RUNTIME-REQUIREMENTS.md|uninstall.sh)
      ;;
    *)
      echo "error: unmanaged path in MANIFEST.sha256: $rel" >&2
      exit 1
      ;;
  esac
done < "$MANIFEST"

# Delete only manifest-listed files and MANIFEST.sha256 itself.
DIRS=""
while IFS= read -r line || [ -n "$line" ]; do
  rel="${line#*  }"
  rm -f "$PREFIX/$rel"
  dir="$(dirname -- "$rel")"
  while [ "$dir" != "." ] && [ "$dir" != "/" ]; do
    DIRS="${DIRS}${dir}
"
    dir="$(dirname -- "$dir")"
  done
done < "$MANIFEST"

rm -f "$MANIFEST"

# Remove empty directories deepest-first using rmdir only (preserves unrelated files / state-dir).
if [ -n "$DIRS" ]; then
  printf '%s' "$DIRS" | sort -ru | while IFS= read -r d; do
    [ -n "$d" ] || continue
    rmdir "$PREFIX/$d" 2>/dev/null || true
  done
fi
rmdir "$PREFIX" 2>/dev/null || true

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


def build_tarball(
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

    # Installed payload entries (all covered by MANIFEST.sha256)
    payload: list[tuple[str, bytes, int]] = [
        ("bin/ts5250-server", server_bytes, 0o755),
        ("bin/ts5250-desktop", desktop_bytes, 0o755),
        ("VERSION", f"{version}\n".encode("utf-8"), 0o644),
        ("RUNTIME-REQUIREMENTS.md", reqdoc_bytes, 0o644),
        ("uninstall.sh", UNINSTALL_SH.encode("utf-8"), 0o755),
    ]
    for rel, data in web_items:
        payload.append((rel, data, 0o644))

    payload.sort(key=lambda item: item[0])

    manifest_lines = [f"{sha256_bytes(data)}  {rel}" for rel, data, _ in payload]
    manifest_bytes = ("\n".join(manifest_lines) + "\n").encode("utf-8")

    # Archive entries include install.sh and MANIFEST.sha256 in addition to payload.
    archive_entries: list[tuple[str, bytes, int]] = list(payload)
    archive_entries.append(("install.sh", INSTALL_SH.encode("utf-8"), 0o755))
    archive_entries.append(("MANIFEST.sha256", manifest_bytes, 0o644))
    archive_entries.sort(key=lambda item: item[0])

    top_dir = f"rs5250-{version}-linux-x86_64"
    output.parent.mkdir(parents=True, exist_ok=True)
    tmp_output = output.parent / f".{output.name}.tmp.{os.getpid()}"

    try:
        with tarfile.open(tmp_output, mode="w:gz", format=tarfile.PAX_FORMAT) as tf:
            created_dirs: set[str] = set()

            def ensure_dir(rel_dir: str) -> None:
                if not rel_dir or rel_dir in created_dirs:
                    return
                parent = os.path.dirname(rel_dir)
                if parent:
                    ensure_dir(parent)
                info = tarfile.TarInfo(name=rel_dir)
                info.type = tarfile.DIRTYPE
                info.mode = 0o755
                info.mtime = 0
                info.uid = 0
                info.gid = 0
                info.uname = "root"
                info.gname = "root"
                tf.addfile(info)
                created_dirs.add(rel_dir)

            ensure_dir(top_dir)
            for rel, data, mode in archive_entries:
                full_name = f"{top_dir}/{rel}"
                ensure_dir(os.path.dirname(full_name))
                info = tarfile.TarInfo(name=full_name)
                info.type = tarfile.REGTYPE
                info.size = len(data)
                info.mode = mode
                info.mtime = 0
                info.uid = 0
                info.gid = 0
                info.uname = "root"
                info.gname = "root"
                tf.addfile(info, io.BytesIO(data))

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
        "payload_count": len(payload),
        "archive_entry_count": len(archive_entries),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Package rs5250 Linux x86_64 distribution archive."
    )
    parser.add_argument("--version", required=True, help="Distribution version (e.g. 0.1.0)")
    parser.add_argument(
        "--server-bin",
        default="target/debug/ts5250-server",
        help="Path to ts5250-server binary",
    )
    parser.add_argument(
        "--desktop-bin",
        default="target/debug/ts5250-desktop",
        help="Path to ts5250-desktop binary",
    )
    parser.add_argument(
        "--web-root",
        default="ui/dist",
        help="Path to built static web assets directory",
    )
    parser.add_argument(
        "--requirements-doc",
        default="docs/reference/linux-distribution.md",
        help="Path to runtime requirements document",
    )
    parser.add_argument("--output", required=True, help="Output .tar.gz path")
    args = parser.parse_args(argv)

    try:
        result = build_tarball(
            version=args.version,
            server_bin=Path(args.server_bin),
            desktop_bin=Path(args.desktop_bin),
            web_root=Path(args.web_root),
            requirements_doc=Path(args.requirements_doc),
            output=Path(args.output),
        )
    except Exception as exc:
        print(f"package-linux error: {exc}", file=sys.stderr)
        return 1

    import json

    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
