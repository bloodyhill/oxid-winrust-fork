# Builds Oxid and puts the release together: dist\oxid-<version>-windows-x64.zip and its SHA-256.
# Run from anywhere: .\oxid\package.ps1 [-Version 0.1.0] [-NoBuild]
param([string]$Version = "0.1.0", [switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root\target" }
if (-not $NoBuild) {
    # Rust writes the full path of every source file into a program (for panic messages): the builder's home folder,
    # and so their user name, would ship in the release. They are cut down to names that say nothing.
    # (This variable replaces the flags of .cargo\config.toml, so the static C runtime is asked for again here.)
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
    $flags = @("-C", "target-feature=+crt-static",
        "--remap-path-prefix=$env:USERPROFILE=~",
        "--remap-path-prefix=$cargoHome=cargo",
        "--remap-path-prefix=$root=oxid")
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release --manifest-path "$root\Cargo.toml" -p topbar -p oxid-settings
    $built = $LASTEXITCODE
    Remove-Item Env:\CARGO_ENCODED_RUSTFLAGS
    if ($built -ne 0) { throw "the build failed" }
    foreach ($exe in "topbar.exe", "oxid-settings.exe") {
        $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$target\release\$exe"))
        if ($text.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$exe still holds a path under $env:USERPROFILE" }
    }
}
$name = "oxid-$Version-windows-x64"
$out = "$root\dist\$name"
Remove-Item $out, "$root\dist\$name.zip" -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$out\licenses" | Out-Null
Copy-Item "$target\release\topbar.exe", "$target\release\oxid-settings.exe" $out
Copy-Item "$PSScriptRoot\install.ps1", "$PSScriptRoot\uninstall.ps1", "$PSScriptRoot\install.cmd", "$PSScriptRoot\uninstall.cmd", "$PSScriptRoot\oxid.rhai", "$PSScriptRoot\InterVariable.ttf" $out
Copy-Item "$PSScriptRoot\licenses\*" "$out\licenses"
Copy-Item "$PSScriptRoot\README.txt" $out
Compress-Archive -Path $out -DestinationPath "$root\dist\$name.zip"
$hash = (Get-FileHash "$root\dist\$name.zip" -Algorithm SHA256).Hash.ToLower()
Set-Content "$root\dist\$name.zip.sha256" "$hash  $name.zip" -Encoding ascii
Write-Host "$root\dist\$name.zip"
Write-Host "sha256 $hash"
