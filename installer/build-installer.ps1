# Builds dist\DAKSLE-DockFind-Setup-<version>.exe from dist\QuickAccess.exe.
# Run build-rust.ps1 first. Installs NSIS with Chocolatey when it is missing.
[CmdletBinding()]
param()
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$cargo = Get-Content -LiteralPath (Join-Path $root "rust\Cargo.toml") -Raw -Encoding UTF8
if ($cargo -notmatch '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"') { throw "No version in rust/Cargo.toml" }
$version = $Matches[1]
$exe = Join-Path $root "dist\QuickAccess.exe"
if (-not (Test-Path -LiteralPath $exe)) { throw "Missing $exe; run build-rust.ps1 first." }

$makensis = Get-Command makensis -ErrorAction SilentlyContinue
if (-not $makensis) {
    $known = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
    if (-not (Test-Path -LiteralPath $known)) {
        choco install nsis -y --no-progress | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "NSIS install failed" }
    }
    $makensis = Get-Item -LiteralPath $known
}
$makensisPath = if ($makensis -is [System.Management.Automation.CommandInfo]) { $makensis.Source } else { $makensis.FullName }

Push-Location (Join-Path $root "installer")
try {
    & $makensisPath /V2 "/DVERSION=$version" "/DEXE=$exe" "/DOUTDIR=$(Join-Path $root 'dist')" setup.nsi
    if ($LASTEXITCODE -ne 0) { throw "makensis failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}
$setup = Join-Path $root "dist\DAKSLE-DockFind-Setup-$version.exe"
if (-not (Test-Path -LiteralPath $setup)) { throw "Missing $setup" }
Write-Host "Installer: $setup"
