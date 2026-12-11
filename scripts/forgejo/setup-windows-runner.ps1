# Prepare a Forgejo Actions Windows runner inside a Windows VM.
# Run this in PowerShell as Administrator inside the Windows VM
# (KVM/QEMU, Proxmox, Hyper-V, VirtualBox, ... on any host).
#
# Required environment (User scope is enough):
#   FORGEJO_RUNNER_TOKEN  org veyhq runner registration token
# Optional:
#   FORGEJO_INSTANCE      default http://192.168.220.136:3000
#   RUNNER_NAME           default windows-1
#   RUNNER_LABELS         default windows-latest,windows-2022
#   RUNNER_WORKDIR        default %ProgramData%\forgejo-runner
$ErrorActionPreference = 'Stop'

$Instance = if ($env:FORGEJO_INSTANCE) { $env:FORGEJO_INSTANCE } else { 'http://192.168.220.136:3000' }
$Token = $env:FORGEJO_RUNNER_TOKEN
$Name = if ($env:RUNNER_NAME) { $env:RUNNER_NAME } else { 'windows-1' }
$Labels = if ($env:RUNNER_LABELS) { $env:RUNNER_LABELS } else { 'windows-1,windows-latest,windows-2022' }
$WorkDir = if ($env:RUNNER_WORKDIR) { $env:RUNNER_WORKDIR } else { Join-Path $env:ProgramData 'forgejo-runner' }

if (-not $Token) {
  throw 'Set FORGEJO_RUNNER_TOKEN (org veyhq registration token from Forgejo UI: Organization settings -> Actions -> Runners).'
}

New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
Set-Location $WorkDir

if (-not (Test-Path .\forgejo-runner.exe)) {
  Write-Host 'Downloading latest forgejo-runner (windows-amd64) ...'
  $rel = Invoke-RestMethod 'https://data.forgejo.org/api/v1/repos/forgejo/runner/releases/latest'
  $asset = $rel.assets | Where-Object { $_.name -like '*windows*amd64*' } | Select-Object -First 1
  if (-not $asset) { throw 'Could not find windows-amd64 runner asset in latest forgejo/runner release.' }
  Invoke-WebRequest $asset.browser_download_url -OutFile runner.tar.gz
  tar -xzf runner.tar.gz
}

Write-Host "Registering runner '$Name' on $Instance with labels: $Labels"
& .\forgejo-runner.exe register --instance $Instance --token $Token --name $Name --labels $Labels --no-interactive
if ($LASTEXITCODE -ne 0) { throw "forgejo-runner register failed ($LASTEXITCODE)" }

$action = New-ScheduledTaskAction -Execute (Join-Path $WorkDir 'forgejo-runner.exe') -Argument 'daemon' -WorkingDirectory $WorkDir
$trigger = New-ScheduledTaskTrigger -AtStartup
Register-ScheduledTask -TaskName 'ForgejoRunner' -Action $action -Trigger $trigger -RunLevel Highest -Force | Out-Null
try { Start-ScheduledTask -TaskName 'ForgejoRunner' } catch { Write-Warning "Could not start scheduled task now: $_" }

Write-Host 'Done. Verify the runner is online in Forgejo: Organization veyhq -> Actions -> Runners.'
Write-Host 'Then run the manual workflow "Windows native (VM runner)" from the Actions tab to test it.'
