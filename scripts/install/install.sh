#!/usr/bin/env bash
set -euo pipefail

PREFIX="${HOME}/.local"
STATE_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/rs5250"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix)
      [[ $# -ge 2 ]] || { echo "Error: --prefix requires a directory argument" >&2; exit 2; }
      PREFIX="$2"
      shift 2
      ;;
    --state-dir)
      [[ $# -ge 2 ]] || { echo "Error: --state-dir requires a directory argument" >&2; exit 2; }
      STATE_DIR="$2"
      shift 2
      ;;
    -h|--help)
      cat <<'EOF'
Usage: ./install.sh [--prefix DIR] [--state-dir DIR]

Installs rs5250 binaries (rs5250-desktop, rs5250-server) into <prefix>/bin
(default: ~/.local/bin) and prepares the state directory
(default: ~/.local/share/rs5250).
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_SRC="${SCRIPT_DIR}/bin"
WEB_SRC="${SCRIPT_DIR}/share/web"
BIN_DST="${PREFIX}/bin"
WEB_DST="${PREFIX}/share/web"

if [[ ! -d "${BIN_SRC}" ]]; then
  echo "Error: bin/ directory not found next to install.sh" >&2
  exit 1
fi

mkdir -p "${BIN_DST}"
mkdir -p "${STATE_DIR}"
chmod 700 "${STATE_DIR}"

installed=()
for exe in "${BIN_SRC}"/*; do
  [[ -f "${exe}" ]] || continue
  name="$(basename "${exe}")"
  install -m 755 "${exe}" "${BIN_DST}/${name}"
  installed+=("${name}")
done

if [[ ${#installed[@]} -eq 0 ]]; then
  echo "Error: no executable files found in ${BIN_SRC}" >&2
  exit 1
fi

if [[ -d "${WEB_SRC}" ]]; then
  mkdir -p "${PREFIX}/share"
  rm -rf "${WEB_DST}"
  cp -R "${WEB_SRC}" "${WEB_DST}"
fi

echo "Installed: ${installed[*]} -> ${BIN_DST}"
if [[ -d "${WEB_DST}" ]]; then
  echo "Web assets: ${WEB_DST}"
fi
echo "State dir: ${STATE_DIR}"

case ":${PATH}:" in
  *":${BIN_DST}:"*) ;;
  *)
    echo ""
    echo "Note: ${BIN_DST} is not in your PATH. Add this to ~/.bashrc or ~/.zshrc:"
    echo "  export PATH=\"${BIN_DST}:\$PATH\""
    ;;
esac

echo ""
echo "Quick start:"
echo "  ${BIN_DST}/rs5250-desktop"
echo "  ${BIN_DST}/rs5250-server --state-dir \"${STATE_DIR}\" --port 8080"
