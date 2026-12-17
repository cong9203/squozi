<#
.SYNOPSIS
    Builds and packages Squozi for Windows x64 (Portable ZIP + Velopack Installer).

.PARAMETER Version
    Release version (SemVer). Defaults to the workspace version in Cargo.toml.

.PARAMETER SkipBuild
    Skip `cargo build --release -p squozi-app` and package the existing release binary.

.PARAMETER OutDir
    Output directory relative to the repo root (or absolute path). Defaults to `dist`.
#>
[CmdletBinding()]
param(
    [string]$Version = "",
    [switch]$SkipBuild,
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$CargoTomlPath = Join-Path $RepoRoot "Cargo.toml"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoContent = Get-Content -Path $CargoTomlPath -Raw
    if ($cargoContent -match '(?ms)\[workspace\.package\].*?^\s*version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        throw "Could not determine [workspace.package] version from $CargoTomlPath"
    }
}

Write-Host "[Squozi] Packaging version $Version..."

if (-not $SkipBuild) {
    Write-Host "[Squozi] Running cargo build --release -p squozi-app..."
    Push-Location $RepoRoot
    try {
        & cargo build --release -p squozi-app
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

$ReleaseExe = Join-Path $RepoRoot "target\release\squozi-app.exe"
if (-not (Test-Path -LiteralPath $ReleaseExe -PathType Leaf)) {
    throw "Release binary not found at $ReleaseExe. Run without -SkipBuild first."
}

$OutRoot = if ([System.IO.Path]::IsPathRooted($OutDir)) {
    $OutDir
} else {
    Join-Path $RepoRoot $OutDir
}

$VelopackStageDir = Join-Path $OutRoot "stage"
$PortableStageDir = Join-Path $OutRoot "portable-stage"
$VelopackOutDir = Join-Path $OutRoot "velopack"
$PortableZipPath = Join-Path $OutRoot "Squozi-$Version-win-x64-portable.zip"
$IconPath = Join-Path $RepoRoot "assets\icons\squozi.ico"

# Clean and recreate strictly separated staging directories.
# CRITICAL: Never place `.portable` inside `dist/stage` (passed to `vpk pack`),
# or the Velopack installer would accidentally ship `.portable` inside `current\`.
foreach ($dir in @($VelopackStageDir, $PortableStageDir)) {
    if (Test-Path -LiteralPath $dir) {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
}

# 1. Populate Velopack staging directory (NO .portable marker)
Copy-Item -LiteralPath $ReleaseExe -Destination (Join-Path $VelopackStageDir "Squozi.exe") -Force
foreach ($noticeFile in @("LICENSE", "LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY_NOTICES", "THIRD_PARTY_NOTICES.txt", "THIRD_PARTY_NOTICES.md")) {
    $candidate = Join-Path $RepoRoot $noticeFile
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        Copy-Item -LiteralPath $candidate -Destination (Join-Path $VelopackStageDir $noticeFile) -Force
    }
}

# 2. Populate Portable staging directory (copy of stage + empty `.portable` marker)
Copy-Item -Path (Join-Path $VelopackStageDir "*") -Destination $PortableStageDir -Recurse -Force
$PortableMarker = Join-Path $PortableStageDir ".portable"
[System.IO.File]::WriteAllBytes($PortableMarker, [byte[]]::new(0))

# 3. Create Portable ZIP using .NET ZipFile (reliably includes dotfiles on Windows PowerShell 5.1)
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (Test-Path -LiteralPath $PortableZipPath) {
    Remove-Item -LiteralPath $PortableZipPath -Force
}
[System.IO.Compression.ZipFile]::CreateFromDirectory(
    $PortableStageDir,
    $PortableZipPath,
    [System.IO.Compression.CompressionLevel]::Optimal,
    $false
)

$zipSizeMb = (Get-Item -LiteralPath $PortableZipPath).Length / 1MB
Write-Host ("[Squozi] Portable ZIP created: {0} ({1:N2} MB)" -f $PortableZipPath, $zipSizeMb)

# 4. Create Velopack Installer Package (Setup.exe + .nupkg + releases.win.json) if `vpk` is installed
$vpkCmd = Get-Command vpk -ErrorAction SilentlyContinue
if ($null -eq $vpkCmd) {
    Write-Host ""
    Write-Host "[Squozi] Velopack CLI ('vpk') is not installed on this machine." -ForegroundColor Yellow
    Write-Host "         Install it with: dotnet tool install -g vpk" -ForegroundColor Yellow
    Write-Host "         Portable ZIP packaging completed successfully."
    exit 0
}

if (Test-Path -LiteralPath $VelopackOutDir) {
    Remove-Item -LiteralPath $VelopackOutDir -Recurse -Force
}
New-Item -ItemType Directory -Path $VelopackOutDir -Force | Out-Null

$vpkArgs = @(
    "pack",
    "--packId", "Squozi",
    "--packVersion", $Version,
    "--packDir", $VelopackStageDir,
    "--mainExe", "Squozi.exe",
    "--runtime", "win-x64",
    "--outputDir", $VelopackOutDir
)
if (Test-Path -LiteralPath $IconPath -PathType Leaf) {
    $vpkArgs += @("--icon", $IconPath)
}

Write-Host "[Squozi] Running vpk pack -> $VelopackOutDir"
& vpk @vpkArgs
if ($LASTEXITCODE -ne 0) {
    throw "vpk pack failed with exit code $LASTEXITCODE"
}

Write-Host "[Squozi] Velopack release artifacts generated in: $VelopackOutDir"
Get-ChildItem -LiteralPath $VelopackOutDir | ForEach-Object {
    Write-Host ("  - {0} ({1:N2} MB)" -f $_.Name, ($_.Length / 1MB))
}
