# Forgejo runners for Vey

Real/native runners register themselves with the Forgejo instance at
`http://192.168.220.136:3000` and then pick up jobs by label.

| Runner | Host | Labels | Used for |
| --- | --- | --- | --- |
| Linux (existing universal) | Linux server (`superstilist-runner`) | `ubuntu-latest`, `ubuntu-24.04` (Docker `node:22-bookworm`) | Fallback/general Forgejo jobs |
| Linux dedicated (to connect) | Linux host (`linux-1`) | `linux-1`, `ubuntu-latest`, `ubuntu-24.04` | Forgejo Linux desktop/release builds |
| Windows VM (to create) | Windows VM on any host (KVM/Proxmox/Hyper-V/VirtualBox) (`windows-1`) | `windows-1`, `windows-latest`, `windows-2022` | Native Windows builds in Forgejo |
| Android (to connect) | Linux host (`android-1`) | `android-1`, `android-latest`, `ubuntu-latest` | Android builds in Forgejo |
| Web (to connect) | Linux host (`web-1`) | `web-1`, `web-latest`, `ubuntu-latest` | Web/WASM + Node checks in Forgejo |
| macOS (to create) | Real Mac on the LAN (`macos-1`) | `macos-latest`, `macos-14` (host runner, macOS only) | Native macOS builds in Forgejo |

## Registration token

On this PC the org `veyhq` registration token is saved in the Windows
**User** environment variable `FORGEJO_RUNNER_TOKEN` (same level as
`FORGEJO_TOKEN`). On a new machine, set it before running a setup script:

```powershell
# PowerShell (this PC already has it; paste a fresh one on a new machine)
[Environment]::SetEnvironmentVariable('FORGEJO_RUNNER_TOKEN', '<token-from-forgejo-ui>', 'User')
```

Fresh tokens: Forgejo UI → Organization **veyhq** → Settings → Actions →
Runners → create/copy the registration token.

## Linux runner (bare metal or VM)

```bash
export FORGEJO_RUNNER_TOKEN='<org-token>'
bash scripts/forgejo/setup-linux-runner.sh
# optional overrides: RUNNER_NAME=linux-1 FORGEJO_INSTANCE=http://192.168.220.136:3000
```

The script downloads the latest `forgejo-runner` binary, registers with
labels `ubuntu-latest:docker://node:22-bookworm,ubuntu-24.04:docker://node:22-bookworm`,
and installs a systemd service when run as root.

## Windows runner (VM)

1. Create a Windows 11/Server VM, enable it to reach
   `http://192.168.220.136:3000`, install Git + Rust (stable, MSVC target).
2. In PowerShell **as Administrator** inside the VM:

```powershell
[Environment]::SetEnvironmentVariable('FORGEJO_RUNNER_TOKEN', '<org-token>', 'User')
# restart the PowerShell session so the env var is picked up
powershell -ExecutionPolicy Bypass -File .\scripts\forgejo\setup-windows-runner.ps1
```

3. Verify the runner shows as online under Organization **veyhq** →
   Actions → Runners, then manually run the
   **"Windows native (VM runner)"** workflow (`.forgejo/workflows/windows-native.yml`)
   from the Actions tab to test a native `cargo build --release`.

## macOS runner (real Mac only)

On a real Mac (Apple Silicon or Intel) that can reach
`http://192.168.220.136:3000`:

```bash
export FORGEJO_RUNNER_TOKEN='<org-token>'
bash scripts/forgejo/setup-macos-runner.sh
# optional overrides: RUNNER_NAME=macos-1 FORGEJO_INSTANCE=http://192.168.220.136:3000
```

The script downloads the matching darwin `forgejo-runner` binary, registers
with labels `macos-latest,macos-14`, and installs a LaunchAgent so the
runner starts at login. This runner is macOS-only (no Linux/Windows/Android
jobs). Verify it is online under Organization **veyhq** → Actions → Runners,
then manually run the **"macOS native (Mac runner)"** workflow
(`.forgejo/workflows/macos-native.yml`) from the Actions tab.

There is no supported way to build/sign macOS apps on a Linux runner
(cross-compile at best is experimental; `codesign` needs macOS). Until a
Mac runner is online, GitHub's `macos-latest` runners in
`.github/workflows/release.yml` remain the macOS build path.
