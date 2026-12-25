$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$NativeDir = Join-Path $RepoRoot "native"
$PublishDir = Join-Path $RepoRoot "artifacts\publish\win-x64"

if (Test-Path $PublishDir) {
    Remove-Item -Recurse -Force $PublishDir
}
New-Item -ItemType Directory -Path $PublishDir -Force | Out-Null

$cargoExe = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargoExe)) {
    $cargoExe = "cargo"
}

Write-Host "Building Oripix (win-x64, Rust + GPUI release single-file)..."
Push-Location $NativeDir
try {
    & $cargoExe build --release --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release --locked failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

$builtExe = Join-Path $NativeDir "target\release\Oripix.exe"
if (-not (Test-Path $builtExe)) {
    throw "Expected Oripix.exe was not found at $builtExe"
}

$outExe = Join-Path $PublishDir "Oripix.exe"
Copy-Item -Path $builtExe -Destination $outExe -Force

$hash = (Get-FileHash -Path $outExe -Algorithm SHA256).Hash.ToLowerInvariant()
$sumsPath = Join-Path $PublishDir "SHA256SUMS.txt"
Set-Content -Path $sumsPath -Value "$hash  Oripix.exe" -Encoding ascii -NoNewline
Add-Content -Path $sumsPath -Value "`n" -NoNewline

$sizeMb = [Math]::Round((Get-Item $outExe).Length / 1MB, 2)
Write-Host "Success: $outExe ($sizeMb MB)"
Write-Host "SHA-256: $hash  Oripix.exe"
