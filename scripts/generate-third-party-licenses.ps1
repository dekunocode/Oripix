$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ManifestPath = Join-Path $RepoRoot "native\Cargo.toml"
$OutPath = Join-Path $RepoRoot "THIRD-PARTY-LICENSES.txt"

$cargoExe = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargoExe)) {
    $cargoExe = "cargo"
}

$meta = (& $cargoExe metadata --manifest-path $ManifestPath --filter-platform x86_64-pc-windows-msvc --format-version 1) | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) {
    throw "cargo metadata failed"
}

$rustLines = [System.Collections.Generic.List[string]]::new()
$rustLines.Add("================================================================================")
$rustLines.Add("Oripix - Third-Party Software Licenses")
$rustLines.Add("================================================================================")
$rustLines.Add("")
$rustLines.Add("Oripix itself is licensed under the MIT License (see LICENSE).")
$rustLines.Add("Below are the resolved third-party Rust crate dependencies included in builds.")
$rustLines.Add("")
$rustLines.Add("--------------------------------------------------------------------------------")
$rustLines.Add("Rust Crates (oripix-app + oripix-core)")
$rustLines.Add("--------------------------------------------------------------------------------")

$rustPkgs = $meta.packages |
    Where-Object { $_.name -notin @("oripix-core", "oripix-app") } |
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

Set-Content -Path $OutPath -Value $rustLines -Encoding UTF8
Write-Host "Generated $OutPath ($($rustPkgs.Count) Rust crates)."
