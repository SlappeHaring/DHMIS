#!/usr/bin/env sh
# Downloads the ready-made dashboard program for this machine from the repo's latest GitHub Release, so you need
# neither Rust nor Node.js. Result: dashboard/bin/dhmis-dash
#
#   ./dashboard/get.sh              latest release
#   ./dashboard/get.sh v0.1.0       a specific release
#   DHMIS_REPO=owner/repo ./dashboard/get.sh    another repo (default: this clone's 'origin')
set -eu
cd "$(dirname "$0")"

case "$(uname -s)" in
  Linux) ;;
  *) echo "The dashboard runs on Kali / Linux only (found $(uname -s)). On Windows use a Kali VM or WSL2 Kali." >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64|amd64)  asset=dhmis-dash-linux-x86_64 ;;
  aarch64|arm64) asset=dhmis-dash-linux-arm64 ;;
  *) echo "No ready-made build for $(uname -m). Build it yourself: ./dashboard/build.sh" >&2; exit 1 ;;
esac

repo="${DHMIS_REPO:-}"
if [ -z "$repo" ]; then
  url="$(git -C .. remote get-url origin 2>/dev/null || true)"
  repo="$(printf '%s' "$url" | sed -n 's#.*github\.com[:/]\([^/]*/[^/]*\)$#\1#p' | sed 's#\.git$##')"
fi
if [ -z "$repo" ]; then
  echo "Can't tell which GitHub repo this is (no github 'origin' remote). Run: DHMIS_REPO=owner/repo $0" >&2
  exit 1
fi

if [ "${DHMIS_DASH_URL:-}" ]; then base="$DHMIS_DASH_URL"   # a mirror, or a local test server
elif [ "${1:-}" ]; then base="https://github.com/$repo/releases/download/$1"
else base="https://github.com/$repo/releases/latest/download"; fi

fetch() {  # fetch URL FILE
  if command -v curl >/dev/null 2>&1; then curl -fsSL -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then wget -q -O "$2" "$1"
  else echo "Needs curl or wget." >&2; return 1; fi
}

mkdir -p bin
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "Downloading $asset from $repo ..."
if ! fetch "$base/$asset" "$tmp/$asset" || ! fetch "$base/$asset.sha256" "$tmp/$asset.sha256"; then
  echo >&2
  echo "No ready-made build found at $base/$asset" >&2
  echo "Either no release has been published yet, or this repo is private. Build it yourself instead:" >&2
  echo "  sudo apt install cargo rustc nodejs npm && ./dashboard/build.sh" >&2
  exit 1
fi
( cd "$tmp" && sha256sum -c "$asset.sha256" >/dev/null ) || { echo "Checksum does not match: download refused." >&2; exit 1; }
install -m 755 "$tmp/$asset" bin/dhmis-dash
echo "Done: dashboard/bin/dhmis-dash"
echo "Run it from the DHMIS folder:  ./dashboard/bin/dhmis-dash"
