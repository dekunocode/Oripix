$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ManifestPath = Join-Path $RepoRoot "native\Cargo.toml"

$cargoExe = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargoExe)) {
    $cargoExe = "cargo"
}

$metaJson = & $cargoExe metadata --manifest-path $ManifestPath --format-version 1
if ($LASTEXITCODE -ne 0) {
    throw "cargo metadata failed with exit code $LASTEXITCODE"
}

$meta = $metaJson | ConvertFrom-Json

$allowedTokens = @(
    "MIT",
    "MIT-0",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "Zlib",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "BSL-1.0",
    "CC0-1.0",
    "CDLA-Permissive-2.0",
    "IJG",
    "Unlicense",
    "0BSD"
)

function Test-SpdxPermissive([string]$expr) {
    $s = $expr.Trim()
    while ($s.StartsWith("(") -and $s.EndsWith(")")) {
        # Strip outer matching parens if they wrap the whole expression
        $depth = 0
        $wrapsWhole = $true
        for ($i = 0; $i -lt $s.Length - 1; $i++) {
            if ($s[$i] -eq '(') { $depth++ }
            elseif ($s[$i] -eq ')') { $depth--; if ($depth -eq 0) { $wrapsWhole = $false; break } }
        }
        if ($wrapsWhole) { $s = $s.Substring(1, $s.Length - 2).Trim() } else { break }
    }

    # Split at top-level OR / '/' (disjunction: any permissive branch suffices)
    $orBranches = [System.Collections.Generic.List[string]]::new()
    $depth = 0; $start = 0
    for ($i = 0; $i -lt $s.Length; $i++) {
        $ch = $s[$i]
        if ($ch -eq '(') { $depth++ }
        elseif ($ch -eq ')') { $depth-- }
        elseif ($depth -eq 0) {
            if ($ch -eq '/') {
                $orBranches.Add($s.Substring($start, $i - $start).Trim())
                $start = $i + 1
            } elseif ($i + 4 -le $s.Length -and $s.Substring($i, 4) -ceq " OR ") {
                $orBranches.Add($s.Substring($start, $i - $start).Trim())
                $start = $i + 4
                $i += 3
            }
        }
    }
    if ($orBranches.Count -gt 0) {
        $orBranches.Add($s.Substring($start).Trim())
        foreach ($branch in $orBranches) {
            if (Test-SpdxPermissive $branch) { return $true }
        }
        return $false
    }

    # Split at top-level AND (conjunction: all branches must be permissive)
    $andBranches = [System.Collections.Generic.List[string]]::new()
    $depth = 0; $start = 0
    for ($i = 0; $i -lt $s.Length; $i++) {
        $ch = $s[$i]
        if ($ch -eq '(') { $depth++ }
        elseif ($ch -eq ')') { $depth-- }
        elseif ($depth -eq 0 -and $i + 5 -le $s.Length -and $s.Substring($i, 5) -ceq " AND ") {
            $andBranches.Add($s.Substring($start, $i - $start).Trim())
            $start = $i + 5
            $i += 4
        }
    }
    if ($andBranches.Count -gt 0) {
        $andBranches.Add($s.Substring($start).Trim())
        foreach ($branch in $andBranches) {
            if (-not (Test-SpdxPermissive $branch)) { return $false }
        }
        return $true
    }

    $token = ($s -replace '\s+WITH\s+.+$', '').Trim()
    return ($allowedTokens -contains $token)
}

$forbiddenCrates = @("rayon", "rayon-core")
$bannedFound = @()
$licenseViolations = @()
$uniqueLicenses = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)

foreach ($pkg in $meta.packages) {
    if ($forbiddenCrates -contains $pkg.name) {
        $bannedFound += "$($pkg.name) $($pkg.version)"
    }

    $lic = $pkg.license
    if ([string]::IsNullOrWhiteSpace($lic)) {
        if (-not [string]::IsNullOrWhiteSpace($pkg.license_file)) {
            $licFilePath = Join-Path (Split-Path -Parent $pkg.manifest_path) $pkg.license_file
            if (Test-Path $licFilePath) {
                $firstLine = (Get-Content -Path $licFilePath -TotalCount 1).Trim()
                if ($firstLine -eq "MIT License") {
                    [void]$uniqueLicenses.Add("MIT (via $($pkg.license_file))")
                    continue
                }
            }
            $lic = "LICENSE-FILE:$($pkg.license_file)"
            $licenseViolations += "$($pkg.name) $($pkg.version): $lic"
        } else {
            $licenseViolations += "$($pkg.name) $($pkg.version): <missing license>"
        }
        continue
    }

    [void]$uniqueLicenses.Add($lic)

    if (-not (Test-SpdxPermissive $lic)) {
        $licenseViolations += "$($pkg.name) $($pkg.version): disallowed license '$lic'"
    }
}

if ($bannedFound.Count -gt 0) {
    throw "Forbidden parallel crates detected in graph: $($bannedFound -join ', ')"
}

if ($licenseViolations.Count -gt 0) {
    throw "License policy violations:`n$($licenseViolations -join "`n")"
}

Write-Host "License & Graph Check PASSED: $($meta.packages.Count) packages, 0 rayon crates."
Write-Host "Unique licenses: $(($uniqueLicenses | Sort-Object) -join ' | ')"
