#!/usr/bin/env bash
# Prepare a Forgejo Actions Linux runner for the veyhq organization.
# Run this on the Linux host (bare metal or VM) that will execute jobs.
#
# Required environment:
#   FORGEJO_RUNNER_TOKEN  org veyhq runner registration token
# Optional:
#   FORGEJO_INSTANCE      default http://192.168.220.136:3000
#   RUNNER_NAME           default linux-1
#   RUNNER_LABELS         default ubuntu-latest + ubuntu-24.04 (node:22-bookworm containers)
#   RUNNER_WORKDIR        default ~/forgejo-runner
set -euo pipefail

INSTANCE="${FORGEJO_INSTANCE:-http://192.168.220.136:3000}"
TOKEN="${FORGEJO_RUNNER_TOKEN:-}"
NAME="${RUNNER_NAME:-linux-1}"
LABELS="${RUNNER_LABELS:-linux-1:docker://node:22-bookworm,ubuntu-latest:docker://node:22-bookworm,ubuntu-24.04:docker://node:22-bookworm}"
WORKDIR="${RUNNER_WORKDIR:-$HOME/forgejo-runner}"

if [ -z "$TOKEN" ]; then
  echo "ERROR: set FORGEJO_RUNNER_TOKEN (org veyhq registration token from Forgejo UI: Organization settings -> Actions -> Runners)." >&2
  exit 1
fi

mkdir -p "$WORKDIR"
cd "$WORKDIR"

BIN=""
if command -v forgejo-runner >/dev/null 2>&1; then
  BIN="$(command -v forgejo-runner)"
elif [ -x ./forgejo-runner ]; then
  BIN="./forgejo-runner"
else
  echo "Downloading latest forgejo-runner (linux-amd64) ..."
  API="https://data.forgejo.org/api/v1/repos/forgejo/runner/releases/latest"
  URL="$(curl -fsSL "$API" | grep -o '"browser_download_url": *"[^"]*linux-amd64[^"]*"' | head -1 | sed 's/.*: *"//; s/"$//')"
  test -n "$URL" || { echo "Could not find linux-amd64 runner asset at $API" >&2; exit 1; }
  curl -fsSL -o runner.tar.gz "$URL"
  tar -xzf runner.tar.gz forgejo-runner
  BIN="./forgejo-runner"
fi

echo "Registering runner '$NAME' on $INSTANCE with labels: $LABELS"
"$BIN" register \
  --instance "$INSTANCE" \
  --token "$TOKEN" \
  --name "$NAME" \
  --labels "$LABELS" \
  --no-interactive

if command -v systemctl >/dev/null 2>&1 && [ "$(id -u)" = "0" ]; then
  BIN_ABS="$(readlink -f "$BIN")"
  cat > /etc/systemd/system/forgejo-runner.service <<UNIT
[Unit]
Description=Forgejo Actions runner ($NAME)
After=network-online.target docker.service
Wants=network-online.target

[Service]
Type=simple
WorkingDirectory=$WORKDIR
ExecStart=$BIN_ABS daemon
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
UNIT
  systemctl daemon-reload
  systemctl enable --now forgejo-runner
  echo "forgejo-runner service started. Verify: systemctl status forgejo-runner"
else
  echo "No systemd/root available; run the runner in foreground:"
  echo "  $BIN daemon"
fi

echo "Done. Verify the runner is online in Forgejo: Organization veyhq -> Actions -> Runners."
