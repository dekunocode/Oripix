$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ManifestPath = Join-Path $RepoRoot "native\Cargo.toml"
$AssetsJsonPath = Join-Path $RepoRoot "src\Oripix.App\obj\project.assets.json"
$OutPath = Join-Path $RepoRoot "THIRD-PARTY-LICENSES.txt"

$cargoExe = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargoExe)) {
    $cargoExe = "cargo"
}

$meta = (& $cargoExe metadata --manifest-path $ManifestPath --format-version 1) | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) {
    throw "cargo metadata failed"
}

$rustLines = [System.Collections.Generic.List[string]]::new()
$rustLines.Add("================================================================================")
$rustLines.Add("Oripix - Third-Party Software Licenses")
$rustLines.Add("================================================================================")
$rustLines.Add("")
$rustLines.Add("Oripix itself is licensed under the MIT License (see LICENSE).")
$rustLines.Add("Below are the resolved third-party dependencies included in builds.")
$rustLines.Add("")
$rustLines.Add("--------------------------------------------------------------------------------")
$rustLines.Add("1. Rust Crates (native engine: oripix_core.dll)")
$rustLines.Add("--------------------------------------------------------------------------------")

$rustPkgs = $meta.packages |
    Where-Object { $_.name -notin @("oripix-core", "oripix-ffi") } |
    Sort-Object name, version

foreach ($pkg in $rustPkgs) {
    $lic = $pkg.license
    if ([string]::IsNullOrWhiteSpace($lic) -and -not [string]::IsNullOrWhiteSpace($pkg.license_file)) {
        $licFile = Join-Path (Split-Path -Parent $pkg.manifest_path) $pkg.license_file
        if (Test-Path $licFile) {
            $firstLine = (Get-Content -Path $licFile -TotalCount 1).Trim()
            $lic = "$firstLine ($($pkg.license_file))"
        } else {
            $lic = $pkg.license_file
        }
    }
    $repo = if ([string]::IsNullOrWhiteSpace($pkg.repository)) { "-" } else { $pkg.repository }
    $rustLines.Add(("- {0} {1} | License: {2} | {3}" -f $pkg.name, $pkg.version, $lic, $repo))
}

$rustLines.Add("")
$rustLines.Add("--------------------------------------------------------------------------------")
$rustLines.Add("2. .NET / NuGet Packages (Oripix.App)")
$rustLines.Add("--------------------------------------------------------------------------------")

if (Test-Path $AssetsJsonPath) {
    $assets = Get-Content -Raw -Path $AssetsJsonPath | ConvertFrom-Json
    $nugetLibs = $assets.libraries.PSObject.Properties |
        Where-Object { $_.Value.type -eq "package" } |
        Sort-Object Name

    foreach ($entry in $nugetLibs) {
        $parts = $entry.Name -split '/', 2
        $name = $parts[0]
        $ver = if ($parts.Length -gt 1) { $parts[1] } else { "" }

        $licenseHint = switch -Wildcard ($name) {
            "Avalonia*" { "MIT" }
            "CommunityToolkit.Mvvm" { "MIT" }
            "HarfBuzzSharp*" { "MIT" }
            "SkiaSharp*" { "MIT (Skia: BSD-3-Clause)" }
            "MicroCom.Runtime" { "MIT" }
            "Tmds.DBus*" { "MIT" }
            "Microsoft.*" { "MIT" }
            "System.*" { "MIT" }
            default { "Permissive (see NuGet package metadata)" }
        }

        $rustLines.Add(("- {0} {1} | License: {2}" -f $name, $ver, $licenseHint))
    }
} else {
    $rustLines.Add("(Run dotnet restore/build first to populate src/Oripix.App/obj/project.assets.json)")
}

$rustLines.Add("")
$rustLines.Add("Note: Microsoft .NET 10 runtime libraries bundled via SelfContained publish")
$rustLines.Add("are licensed under the MIT License (https://github.com/dotnet/runtime).")

Set-Content -Path $OutPath -Value $rustLines -Encoding UTF8
Write-Host "Generated $OutPath ($($rustPkgs.Count) Rust crates)."
