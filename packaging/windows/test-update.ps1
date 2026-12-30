# Checks that the rutex that is installed updates itself, from a pretended
# release with the installer in dist. It has to have its LaTeX already.
$ErrorActionPreference = "Stop"
$app = "$env:LOCALAPPDATA\Programs\rutex"
$tex = "$env:LOCALAPPDATA\rutex\tex"
$update = "$env:LOCALAPPDATA\rutex\cache\update"

New-Item -ItemType Directory -Force rel\latest\download, rel\download\v99.0.0 | Out-Null
Copy-Item dist\rutex-windows-setup.exe rel\download\v99.0.0
$sum = (Get-FileHash rel\download\v99.0.0\rutex-windows-setup.exe).Hash
Set-Content rel\latest\download\updates.txt "version 99.0.0`n$sum  rutex-windows-setup.exe"
$env:RUTEX_UPDATES = "file:///" + "$PWD/rel".Replace("\", "/")

function Start-Rutex { Start-Process "$app\bin\rutex.exe" -ArgumentList "$PWD/hello" -PassThru }
function Close-Rutex($p) {
  $p.CloseMainWindow() | Out-Null
  if (-not $p.WaitForExit(20000)) { throw "rutex does not close" }
}
# Until what it downloaded is whole and checked.
function Wait-Download {
  foreach ($n in 1..60) { Start-Sleep 1; if (Test-Path "$update\99.0.0-rutex-windows-setup.exe") { Start-Sleep 3; return } }
  throw "nothing was downloaded"
}
function Setups { Get-Process | Where-Object Name -like "*rutex-windows-setup*" }
function Wait-Setup {
  Start-Sleep 2
  foreach ($n in 1..120) { if (-not (Setups)) { return }; Start-Sleep 1 }
  throw "the installer does not end"
}

# Opened again right away: that one must go on working, and nothing change.
Set-Content "$app\bin\before.txt" "the version of before"
$p = Start-Rutex; Wait-Download; Close-Rutex $p
if (-not (Setups)) { throw "the installer did not start" }
$p = Start-Rutex
Wait-Setup
if ($p.HasExited) { throw "the installer closed rutex" }
Get-Item "$app\bin\before.txt", "$app\bin\rutex.exe", "$app\share", "$app\lib" | Out-Null
"Opened meanwhile: left as it was"

# Closed for good: there is a new one. And it repairs a LaTeX without its fonts.
Close-Rutex $p
Wait-Setup
if (Test-Path "$app\bin\before.txt") { throw "it was not updated" }
if ((Get-ChildItem $app -Directory).Name -join " " -ne "bin lib share") { throw "something was left behind: $(Get-ChildItem $app)" }
"Closed: updated"

$path = $env:PATH; $env:PATH = "$tex\bin\windows;$path"
& "$tex\bin\windows\tlmgr.bat" remove cm-super | Select-Object -Last 3
if (Test-Path "$tex\tlpkg\tlpobj\cm-super.tlpobj") { throw "cm-super is still there" }
# In the PATH, it would be the one of the system, which rutex never touches.
$env:PATH = $path
$env:RUTEX_UPDATES = "file:///nothing"
$p = Start-Rutex
foreach ($n in 1..90) { Start-Sleep 1; if (Test-Path "$tex\tlpkg\tlpobj\cm-super.tlpobj") { break } }
Get-Item "$tex\tlpkg\tlpobj\cm-super.tlpobj" | Out-Null
if ($p.HasExited) { throw "the new one does not work" }
"The new one starts and has installed the fonts again"
Close-Rutex $p
