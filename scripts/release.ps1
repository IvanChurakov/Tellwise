<#
.SYNOPSIS
  Builds a signed release and prepares the files for the releases repository on GitHub.

.DESCRIPTION
  1. Regenerates THIRD-PARTY-NOTICES.txt from the current dependencies.
  2. Signs the update with the private key (default: %USERPROFILE%\.tauri\interview-helper.key).
  3. Builds the NSIS installer (tauri build).
  4. Writes publish\v<version>\: the installer under a name without spaces and latest.json
     with its signature and download address.
  Upload both files to a GitHub release tagged v<version> in the repository named in
  src-tauri\src\updater.rs (RELEASES). Nothing is uploaded by this script.

.EXAMPLE
  .\scripts\release.ps1 -Notes "- Faster answers`n- Question bank"
#>
param(
  [string]$Notes = '',
  # Overrides RELEASES from updater.rs (for a trial run; the app itself asks RELEASES).
  [string]$Repo = '',
  [string]$Key = "$env:USERPROFILE\.tauri\interview-helper.key"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

$version = (Get-Content "$root\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version
$match = Select-String -Path "$root\src-tauri\src\updater.rs" -Pattern 'pub const RELEASES: &str = "([^"]+)"'
$repo = if ($Repo) { $Repo } else { $match.Matches[0].Groups[1].Value }
if ($repo -like 'OWNER/*') { throw 'Put your releases repository ("owner/name") into RELEASES in src-tauri\src\updater.rs first.' }
if (-not (Test-Path $Key)) { throw "No signing key at $Key (see the releases section of docs\DEVELOPMENT.md)." }

# The key goes to the build through the environment only, never into a file in the repository.
$env:TAURI_SIGNING_PRIVATE_KEY = $Key
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
Push-Location $root
try {
  # The notices ship inside the app, so they must describe exactly this build.
  node scripts/notices.mjs
  if ($LASTEXITCODE -ne 0) { throw "notices failed ($LASTEXITCODE)" }
  npx tauri build
  if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" }
} finally {
  Pop-Location
  Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}

# The build's target directory (src-tauri\.cargo\config.toml) is \ih-target on the repo's drive.
$drive = Split-Path -Qualifier $root
$bundle = "$drive\ih-target\release\bundle\nsis"
$installer = Join-Path $bundle "Tellwise_${version}_x64-setup.exe"
$signature = "$installer.sig"
foreach ($f in $installer, $signature) { if (-not (Test-Path $f)) { throw "Missing $f" } }

$out = "$drive\ih-target\release\publish\v$version"
New-Item -ItemType Directory -Force $out | Out-Null
# GitHub turns spaces in asset names into dots; a name without them keeps the address predictable.
$asset = "tellwise_${version}_x64-setup.exe"
Copy-Item $installer (Join-Path $out $asset) -Force

$latest = [ordered]@{
  version   = $version
  notes     = $Notes
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = [ordered]@{
    'windows-x86_64' = [ordered]@{
      signature = (Get-Content $signature -Raw).Trim()
      url       = "https://github.com/$repo/releases/download/v$version/$asset"
    }
  }
}
$json = $latest | ConvertTo-Json -Depth 5
[System.IO.File]::WriteAllText((Join-Path $out 'latest.json'), $json, (New-Object System.Text.UTF8Encoding $false))

Write-Host ""
Write-Host "Release v$version is ready in $out"
Write-Host "Upload both files to a new release tagged v$version at https://github.com/$repo/releases/new"
Write-Host "  - $asset"
Write-Host "  - latest.json"
