# Iron Furnaces PC test: start profile if814 offscreen with its own control socket, run a python test, quit.
param([string]$Test='suite.py', [string]$World='IFTest', [string]$Label='run', [string]$Config='', [string]$OldConfig='', [switch]$QuietSound)
$ErrorActionPreference='Stop'
$root='Z:/AE2Converter-build'
$lab="$root/tmp/if-pc"
$tag='dev-2026-12-02-814d486'
$instance="Z:/Sunrise/game/instances/if814"
$build=(Get-Content "$lab/native-build.txt" -Raw).Trim()
$stamp=Get-Date -Format 'yyyyMMdd-HHmmss'
$out="$lab/runs/$Label-$stamp"; New-Item -ItemType Directory -Force "$out/shots" | Out-Null
$control="$out/control.json"
if (Test-Path "$root/PAUSED-USER-PLAYING.txt") { throw 'Game tests paused' }
$others=@(Get-Process -Name sunrise-client,sunrise-dev -ErrorAction SilentlyContinue | Where-Object { !$_.HasExited -and $_.Id -ne 30144 })
if ($others.Count -ge 3) { throw "Three test games already run: $($others.Id)" }
$opts=@('renderDistance:6','simulationDistance:5','enableVsync:false','maxFps:60','guiScale:2','pauseOnLostFocus:false')
# Muted; -QuietSound (the sounds check, coordinator's request): master 0.01 and blocks 0.5, so sounds play near-silently.
foreach($cat in 'master','music','record','weather','block','hostile','neutral','player','ambient','voice','ui'){
  $v='0.0'; if($QuietSound -and $cat -eq 'master'){ $v='0.01' }; if($QuietSound -and $cat -eq 'block'){ $v='0.5' }
  $opts+="soundCategory_${cat}:$v" }
Set-Content "$instance/options.txt" $opts -Encoding ASCII
$cfg="$instance/config"
New-Item -ItemType Directory -Force $cfg | Out-Null
Remove-Item "$cfg/ironfurnaces*.toml" -ErrorAction SilentlyContinue
if ($Config) { Copy-Item $Config "$cfg/ironfurnaces-common.toml" }
# -OldConfig: an old release's flat config/ironfurnaces.toml, to check that it migrates.
if ($OldConfig) { Copy-Item $OldConfig "$cfg/ironfurnaces.toml" }
$game=Start-Process -FilePath "$build/sunrise-client.exe" -WorkingDirectory $instance -ArgumentList @('--resources',"Z:/Sunrise/launcher/versions/$tag/.local/sunrise-client/26.3",'--game-dir',$instance,'--width','1280','--height','720','--control','--control-socket',$control,'--offscreen') -WindowStyle Hidden -PassThru -RedirectStandardOutput "$out/game.stdout" -RedirectStandardError "$out/game.stderr"
try {
  for($i=0; $i -lt 180 -and -not (Test-Path $control); $i++){ if($game.HasExited){ throw "Game exited $($game.ExitCode)" }; Start-Sleep -Seconds 1 }
  if(-not (Test-Path $control)){ throw 'Control socket did not come up' }
  $env:IF_CTL="$build/sunrise-ctl.exe"; $env:IF_SOCK=$control; $env:IF_OUT=$out; $env:IF_WORLD=$World; $env:IF_INSTANCE=$instance; $env:IF_BUILD=$build
  $ErrorActionPreference='Continue'
  & cmd /c "python -u `"$lab/$Test`" > `"$out/test.out`" 2>&1"
  Get-Content "$out/test.out" | Select-String -Pattern '^(PASS|FAIL)|pass [0-9]+ fail|Traceback|Error' | ForEach-Object { $_.Line }
} finally {
  try { & "$build/sunrise-ctl.exe" --socket $control --timeout 30 quit | Out-Null } catch {}
  if (-not $game.WaitForExit(60000)) { Stop-Process -Id $game.Id -Force }
  Write-Output "run folder $out"
}
