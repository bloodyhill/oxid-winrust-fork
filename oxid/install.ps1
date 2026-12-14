# Installs Oxid over the bar of an installed WinRust: replaces topbar.exe (the stock one is kept as topbar.stock.exe),
# puts Oxid's settings app and the Inter font next to it, switches the bar's style to Oxid (your colors.txt from before
# is kept as colors.before-oxid.txt) and adds the "Oxid shortcuts" mod. Run it again after a WinRust update puts the
# stock bar back, or to update Oxid. Undo: uninstall.ps1.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    # the user's own mods folder, read before elevating (an administrator's token may belong to another account)
    Start-Process powershell -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -ModsDir `"$env:APPDATA\WinRust\mods`""
    return
}
$ModsDir = if ($args.Count -ge 2 -and $args[0] -eq '-ModsDir') { $args[1] } else { "$env:APPDATA\WinRust\mods" }

$bar = "$env:ProgramFiles\topbar"
$data = "$env:ProgramData\WinRust"
if (-not (Test-Path "$bar\topbar.exe")) {
    Write-Host "WinRust's bar was not found in $bar." -ForegroundColor Yellow
    Write-Host "Oxid is a style for it: install WinRust first (https://github.com/Lemxy/WinRust), then run this again."
    Read-Host "Press Enter to close"
    return
}
foreach ($f in 'topbar.exe', 'oxid-settings.exe', 'InterVariable.ttf', 'oxid.rhai') {
    if (-not (Test-Path "$here\$f")) { Write-Host "$f is missing next to this script: extract the whole zip first." -ForegroundColor Yellow; Read-Host "Press Enter to close"; return }
}

Write-Host "Stopping the bar..."
schtasks /End /TN topbar 2>$null | Out-Null
Get-Process topbar, oxid-settings, glass-settings -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 800

if (-not (Test-Path "$bar\topbar.stock.exe")) {
    Copy-Item "$bar\topbar.exe" "$bar\topbar.stock.exe"
    Write-Host "Stock bar kept as topbar.stock.exe"
}
Copy-Item "$here\topbar.exe" "$bar\topbar.exe" -Force
Copy-Item "$here\oxid-settings.exe" "$bar\oxid-settings.exe" -Force
Copy-Item "$here\InterVariable.ttf" "$bar\InterVariable.ttf" -Force
New-Item -ItemType Directory -Force "$bar\oxid-licenses" | Out-Null
Copy-Item "$here\licenses\*" "$bar\oxid-licenses\" -Force

New-Item -ItemType Directory -Force $data | Out-Null
# what builds from before Oxid had its name left behind
foreach ($n in 'colors', 'style') {
    if ((Test-Path "$data\$n.before-macos.txt") -and -not (Test-Path "$data\$n.before-oxid.txt")) { Move-Item "$data\$n.before-macos.txt" "$data\$n.before-oxid.txt" }
}
Remove-Item "$bar\glass-settings.exe", "$bar\Inter-LICENSE.txt", "$bar\rust-glass-LICENSE-MIT.txt", "$bar\rust-glass-LICENSE-APACHE.txt", "$ModsDir\macos-feel.rhai" -ErrorAction SilentlyContinue

# first install only: the colors of the previous style are put aside. Colors chosen since (in Oxid) stay.
if ((Test-Path "$data\colors.txt") -and -not (Test-Path "$data\colors.before-oxid.txt") -and -not (Test-Path "$data\style.before-oxid.txt")) {
    Move-Item "$data\colors.txt" "$data\colors.before-oxid.txt"
    Write-Host "Your custom colors were kept in colors.before-oxid.txt"
}
if (-not (Test-Path "$data\style.before-oxid.txt") -and (Test-Path "$data\style.txt")) {
    Copy-Item "$data\style.txt" "$data\style.before-oxid.txt"
}
Set-Content "$data\style.txt" "oxid" -NoNewline -Encoding ascii
Set-Content "$data\bar-opacity.txt" "100" -NoNewline -Encoding ascii
Set-Content "$data\side.txt" "bottom" -NoNewline -Encoding ascii
# the bar's theme list: one line for Oxid (and none under its old name)
$themes = "$data\themes.txt"
$keep = @()
if (Test-Path $themes) { $keep = @(Get-Content $themes -Encoding utf8 | Where-Object { $_ -and $_ -notlike "macOS`tmacos*" -and $_ -notlike "Oxid`toxid*" }) }
# no byte order mark: the bar would take it for a part of the first theme's name
[IO.File]::WriteAllLines($themes, [string[]]($keep + "Oxid`toxid`t100`t"), (New-Object Text.UTF8Encoding $false))

New-Item -ItemType Directory -Force $ModsDir | Out-Null
Copy-Item "$here\oxid.rhai" "$ModsDir\oxid.rhai" -Force

# Oxid's settings in the Start menu
$ws = New-Object -ComObject WScript.Shell
$lnk = $ws.CreateShortcut("$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Oxid.lnk")
$lnk.TargetPath = "$bar\oxid-settings.exe"
$lnk.WorkingDirectory = $bar
$lnk.Description = "Oxid settings"
$lnk.Save()

Write-Host "Starting the bar..."
schtasks /Run /TN topbar 2>$null | Out-Null
Start-Sleep -Seconds 2
if (-not (Get-Process topbar -ErrorAction SilentlyContinue)) { Start-Process "$bar\topbar.exe" }
Write-Host "Done: Oxid is on. Right-click the dock -> Oxid settings to tune it; Bar settings -> Theme switches styles." -ForegroundColor Green
Start-Sleep -Seconds 3
