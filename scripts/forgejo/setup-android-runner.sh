#!/usr/bin/env bash
# Prepare a dedicated Forgejo Actions Android runner (Linux host).
# Reuses setup-linux-runner.sh with android-specific name/labels.
set -euo pipefail

export RUNNER_NAME="${RUNNER_NAME:-android-1}"
export RUNNER_LABELS="${RUNNER_LABELS:-android-1:docker://node:22-bookworm,android-latest:docker://node:22-bookworm,ubuntu-latest:docker://node:22-bookworm}"
if [ -z "${FORGEJO_RUNNER_TOKEN:-}" ] && [ -n "${FORGEJO_RUNNER_ANDROID_TOKEN:-}" ]; then
  export FORGEJO_RUNNER_TOKEN="$FORGEJO_RUNNER_ANDROID_TOKEN"
fi

exec bash "$(dirname "$0")/setup-linux-runner.sh"
