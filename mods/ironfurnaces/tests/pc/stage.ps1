# Iron Furnaces PC test: stage profile if814 (Dev 814d486) with ironfurnaces.smod + GuideME, native-build under the nb-lock.
$ErrorActionPreference='Stop'
$env:TEMP='Z:/AE2Converter-build/tmp'; $env:TMP=$env:TEMP
$root='Z:/AE2Converter-build'
$lab="$root/tmp/if-pc"
$launcher="$root/launcher-1.3.11/sunrise-launcher.exe"
$tag='dev-2026-12-02-814d486'
$name='if814'
$instance="Z:/Sunrise/game/instances/$name"
function Invoke-Launcher($arguments, $label) {
  $cmd=Start-Process -FilePath $launcher -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput "$lab/$label.log" -RedirectStandardError "$lab/$label.err"
  Get-Content "$lab/$label.log","$lab/$label.err" -Tail 15
  if ($cmd.ExitCode -ne 0) { throw "$label exited $($cmd.ExitCode)" }
}
if (Test-Path "$root/PAUSED-USER-PLAYING.txt") { throw 'Game tests paused' }
. "$root/nb-lock.ps1"
Enter-NbLock 'ironfurnaces-parity'
try {
  if (-not (Test-Path $instance)) { Invoke-Launcher @('instance','create',$name) 'instance' }
  for($try=1;;$try++){ try { Invoke-Launcher @('switch',$tag,'--profile',$name) 'switch'; break } catch { if($try -ge 6){ throw }; Write-Output "switch retry $try"; Start-Sleep -Seconds 30 } }
  $mods="$instance/sunrise-native-mods"
  New-Item -ItemType Directory -Force $mods | Out-Null
  Get-ChildItem $mods -Filter '*.smod' | Remove-Item -Force
  Copy-Item "$lab/ironfurnaces.smod" "$mods/ironfurnaces.smod" -Force
  Copy-Item "$lab/guideme.smod" "$mods/guideme.smod" -Force
  Set-Content "$instance/sunrise-mods.txt" -Value @('mod.ironfurnaces:true','mod.guideme:true','mod.jei:true') -Encoding ASCII
  Invoke-Launcher @('native-build','--instance',$name,'--version',$tag,'--trust-native-code') 'native'
  $hit=Select-String -Path "$lab/native.log","$lab/native.err" -Pattern '(native-[0-9a-f]+-[0-9a-f]+) built' | Select-Object -Last 1
  if (-not $hit) { throw 'No native build ID in launcher output' }
  $build=$hit.Matches[0].Groups[1].Value
  $meta=Get-Content "Z:/Sunrise/launcher/versions/$build/native-mods.json" -Raw | ConvertFrom-Json
  $ids=@($meta.libraries | Where-Object kind -EQ 'mod' | ForEach-Object mod)
  Write-Output "native build $build mods: $ids base $($meta.base) sunrise $($meta.sunrise)"
  if ($ids -notcontains 'ironfurnaces' -or $ids -notcontains 'guideme') { throw "Unexpected native package list $ids" }
  if ($meta.sunrise -ne '814d486a73389a36d02a4e5b1e04e43edd13a439') { throw 'Wrong engine build' }
  $versions='Z:/Sunrise/launcher/versions'
  $officialPackages="$versions/$tag/sunrise-native-mods"
  $source="$versions/$build"
  $runBuild=$source
  $missing=@(Get-ChildItem -LiteralPath $officialPackages -Directory -ErrorAction SilentlyContinue | Where-Object { -not (Test-Path "$source/sunrise-native-mods/$($_.Name)/sunrise-mod.toml") })
  if ($missing.Count) {
    $runBuild="$lab/runtime-$build"
    if (-not (Test-Path $runBuild)) { Copy-Item -LiteralPath $source -Destination $runBuild -Recurse }
    foreach($package in $missing) {
      $destination="$runBuild/sunrise-native-mods/$($package.Name)"
      if (-not (Test-Path $destination)) { Copy-Item -LiteralPath $package.FullName -Destination $destination -Recurse }
    }
  }
  Set-Content "$lab/native-build.txt" $runBuild -Encoding ASCII
  Write-Output "run build $runBuild"
} finally { Exit-NbLock }
