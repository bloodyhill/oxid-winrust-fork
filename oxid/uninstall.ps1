# Puts the stock WinRust bar back, with your previous style and colors, and removes Oxid's settings app, its settings
# and the "Oxid shortcuts" mod.
$ErrorActionPreference = 'Stop'
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    Start-Process powershell -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -ModsDir `"$env:APPDATA\WinRust\mods`""
    return
}
$ModsDir = if ($args.Count -ge 2 -and $args[0] -eq '-ModsDir') { $args[1] } else { "$env:APPDATA\WinRust\mods" }
$bar = "$env:ProgramFiles\topbar"
$data = "$env:ProgramData\WinRust"

schtasks /End /TN topbar 2>$null | Out-Null
Get-Process topbar, oxid-settings, glass-settings -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 800
if (Test-Path "$bar\topbar.stock.exe") {
    Move-Item "$bar\topbar.stock.exe" "$bar\topbar.exe" -Force
}
Remove-Item "$bar\InterVariable.ttf", "$bar\oxid-settings.exe", "$bar\glass-settings.exe", "$bar\Inter-LICENSE.txt", "$bar\rust-glass-LICENSE-MIT.txt", "$bar\rust-glass-LICENSE-APACHE.txt" -ErrorAction SilentlyContinue
Remove-Item "$bar\oxid-licenses" -Recurse -ErrorAction SilentlyContinue
Remove-Item "$data\glass.txt", "$data\dock-apps.txt", "$data\dock-seen.txt" -ErrorAction SilentlyContinue
Remove-Item "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Oxid.lnk", "$ModsDir\oxid.rhai", "$ModsDir\macos-feel.rhai" -ErrorAction SilentlyContinue
# the style and the colors from before (builds from before Oxid had its name kept them as *.before-macos.txt)
$style = @("$data\style.before-oxid.txt", "$data\style.before-macos.txt") | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($style) { Move-Item $style "$data\style.txt" -Force } else { Set-Content "$data\style.txt" "normal" -NoNewline -Encoding ascii }
$colors = @("$data\colors.before-oxid.txt", "$data\colors.before-macos.txt") | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($colors) { Move-Item $colors "$data\colors.txt" -Force }
$themes = "$data\themes.txt"
if (Test-Path $themes) {
    $keep = @(Get-Content $themes -Encoding utf8 | Where-Object { $_ -and $_ -notlike "macOS`tmacos*" -and $_ -notlike "Oxid`toxid*" })
    if ($keep.Count) { [IO.File]::WriteAllLines($themes, [string[]]$keep, (New-Object Text.UTF8Encoding $false)) } else { Remove-Item $themes }
}
schtasks /Run /TN topbar 2>$null | Out-Null
Write-Host "The stock bar is back."
Start-Sleep -Seconds 3
