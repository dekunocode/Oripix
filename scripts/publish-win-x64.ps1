$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$AppProj = Join-Path $RepoRoot "src\Oripix.App\Oripix.App.csproj"
$PublishDir = Join-Path $RepoRoot "artifacts\publish\win-x64"

if (Test-Path $PublishDir) {
    Remove-Item -Recurse -Force $PublishDir
}

Write-Host "Publishing Oripix (win-x64, single-file)..."
dotnet publish $AppProj `
    -c Release `
    -r win-x64 `
    --self-contained true `
    -p:PublishSingleFile=true `
    -p:IncludeNativeLibrariesForSelfExtract=true `
    -p:EnableCompressionInSingleFile=true `
    -p:DebugType=none `
    -p:DebugSymbols=false `
    -o $PublishDir

if ($LASTEXITCODE -ne 0) {
    throw "dotnet publish failed with exit code $LASTEXITCODE"
}

$exePath = Join-Path $PublishDir "Oripix.exe"
if (-not (Test-Path $exePath)) {
    throw "Expected Oripix.exe was not found at $exePath"
}

$loosePdbs = Get-ChildItem -Path $PublishDir -Filter "*.pdb"
if ($loosePdbs.Count -gt 0) {
    $loosePdbs | Remove-Item -Force
}

$looseDlls = Get-ChildItem -Path $PublishDir -Filter "*.dll"
if ($looseDlls.Count -gt 0) {
    $names = ($looseDlls | Select-Object -ExpandProperty Name) -join ", "
    throw "Unexpected loose DLLs found in publish output: $names"
}

$sizeMb = [Math]::Round((Get-Item $exePath).Length / 1MB, 2)
Write-Host "Success: $exePath ($sizeMb MB, no loose DLLs)"
