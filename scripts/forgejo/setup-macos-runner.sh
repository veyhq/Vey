#!/usr/bin/env bash
# Prepare a Forgejo Actions macOS runner on a real Mac.
# Run this on the Mac host (macOS 13+, Apple Silicon or Intel).
# This is macOS-only: it registers a single macos-* host runner and
# does not set up Linux, Windows, or Android jobs.
#
# Required environment:
#   FORGEJO_RUNNER_TOKEN  org veyhq runner registration token
# Optional:
#   FORGEJO_INSTANCE      default http://192.168.220.136:3000
#   RUNNER_NAME           default macos-1
#   RUNNER_LABELS         default macos-latest,macos-14
#   RUNNER_WORKDIR        default ~/forgejo-runner
set -euo pipefail

INSTANCE="${FORGEJO_INSTANCE:-http://192.168.220.136:3000}"
TOKEN="${FORGEJO_RUNNER_TOKEN:-}"
NAME="${RUNNER_NAME:-macos-1}"
LABELS="${RUNNER_LABELS:-macos-latest,macos-14}"
WORKDIR="${RUNNER_WORKDIR:-$HOME/forgejo-runner}"

if [ -z "$TOKEN" ]; then
  echo "ERROR: set FORGEJO_RUNNER_TOKEN (org veyhq registration token from Forgejo UI: Organization settings -> Actions -> Runners)." >&2
  exit 1
fi

case "$(uname -s)" in
  Darwin) ;;
  *) echo "ERROR: this script must run on macOS." >&2; exit 1 ;;
esac

case "$(uname -m)" in
  arm64) ASSET_ARCH="darwin-arm64" ;;
  x86_64) ASSET_ARCH="darwin-amd64" ;;
  *) echo "Unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac

mkdir -p "$WORKDIR"
cd "$WORKDIR"

if ! command -v forgejo-runner >/dev/null 2>&1 && [ ! -x ./forgejo-runner ]; then
  echo "Downloading latest forgejo-runner ($ASSET_ARCH) ..."
  API="https://data.forgejo.org/api/v1/repos/forgejo/runner/releases/latest"
  URL="$(curl -fsSL "$API" | grep -o "\"browser_download_url\": *\"[^\"]*${ASSET_ARCH}[^\"]*\"" | head -1 | sed 's/.*: *"//; s/"$//')"
  test -n "$URL" || { echo "Could not find $ASSET_ARCH runner asset at $API" >&2; exit 1; }
  curl -fsSL -o runner.tar.gz "$URL"
  tar -xzf runner.tar.gz forgejo-runner
fi

BIN="./forgejo-runner"
command -v forgejo-runner >/dev/null 2>&1 && BIN="$(command -v forgejo-runner)"

echo "Registering runner '$NAME' on $INSTANCE with labels: $LABELS"
"$BIN" register \
  --instance "$INSTANCE" \
  --token "$TOKEN" \
  --name "$NAME" \
  --labels "$LABELS" \
  --no-interactive

PLIST="$HOME/Library/LaunchAgents/org.vey.forgejo-runner.plist"
BIN_ABS="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
mkdir -p "$(dirname "$PLIST")"
cat > "$PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>org.vey.forgejo-runner</string>
<key>ProgramArguments</key><array><string>$BIN_ABS</string><string>daemon</string></array>
<key>WorkingDirectory</key><string>$WORKDIR</string>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
<key>StandardOutPath</key><string>$WORKDIR/runner.log</string>
<key>StandardErrorPath</key><string>$WORKDIR/runner.log</string>
</dict></plist>
PLIST

launchctl bootstrap "gui/$(id -u)" "$PLIST" 2>/dev/null || launchctl load "$PLIST" || true
echo "macOS runner service installed via LaunchAgent: $PLIST"
echo "Done. Verify the runner is online in Forgejo: Organization veyhq -> Actions -> Runners."
echo "Then run the manual workflow \"macOS native (Mac runner)\" from the Actions tab to test it."
