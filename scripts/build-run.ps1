#Requires -Version 5.1
<#
.SYNOPSIS
  Build only what changed, then start build\Gazer.exe.

.DESCRIPTION
  Configures the Qt MinGW tree when build\build.ninja is missing. After that,
  Ninja recompiles stale outputs and relinks only if one of those outputs
  changed. An up-to-date tree starts the app without compiling.

  Corrosion's cargo and cxxbridge rules name outputs those tools never write,
  so Ninja would otherwise relink on every run. Stamp files in the build tree
  keep that from happening. Rust sources still rebuild when they are newer
  than the last cargo build this script recorded.

.PARAMETER Configuration
  CMake build type used when configuring. Default: Release

.PARAMETER Configure
  Run CMake even when build\build.ninja already exists.

.PARAMETER SkipConfigure
  Accepted for older commands. Configure already runs only when needed.

.PARAMETER NoRun
  Build and leave the app stopped.

.EXAMPLE
  .\scripts\build-run.ps1
  .\scripts\build-run.ps1 -NoRun
  .\scripts\build-run.ps1 -Configure
#>
[CmdletBinding()]
param(
    [string]$Configuration = "Release",
    [switch]$Configure,
    [switch]$SkipConfigure,
    [switch]$NoRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$BuildDir = Join-Path $RepoRoot "build"
$Exe = Join-Path $BuildDir "Gazer.exe"
$Lib = Join-Path $BuildDir "libgazer_core_ffi.a"
$RustBuilt = Join-Path $BuildDir ".gazer-rust-built"

function Find-Tool([string[]]$Candidates, [string]$Name) {
    foreach ($c in $Candidates) {
        if ($c -and (Test-Path -LiteralPath $c)) {
            return (Resolve-Path -LiteralPath $c).Path
        }
    }
    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

function Read-CacheValue([string]$Key) {
    $cache = Join-Path $BuildDir "CMakeCache.txt"
    if (-not (Test-Path -LiteralPath $cache)) { return $null }
    foreach ($line in Get-Content -LiteralPath $cache) {
        if ($line.StartsWith("${Key}:")) {
            $eq = $line.IndexOf("=")
            if ($eq -ge 0) { return $line.Substring($eq + 1).Trim() }
        }
    }
    return $null
}

function Get-NewestRustTime {
    $script:rustNewest = [datetime]::MinValue
    function Walk([string]$dir) {
        foreach ($item in (Get-ChildItem -LiteralPath $dir -Force -ErrorAction SilentlyContinue)) {
            if ($item.PSIsContainer) {
                if ($item.Name -eq "target") { continue }
                Walk $item.FullName
            } elseif ($item.Extension -eq ".rs" -or $item.Extension -eq ".toml") {
                if ($item.LastWriteTime -gt $script:rustNewest) { $script:rustNewest = $item.LastWriteTime }
            }
        }
    }
    foreach ($dir in @(
        (Join-Path $RepoRoot "gazer-core"),
        (Join-Path $RepoRoot "gazer-core-ffi")
    )) {
        if (Test-Path -LiteralPath $dir) { Walk $dir }
    }
    return $script:rustNewest
}

function Test-RustNeedsCargo {
    if (-not (Test-Path -LiteralPath $Lib)) { return $true }
    $newest = Get-NewestRustTime
    if ($newest -eq [datetime]::MinValue) { return $false }
    $built = (Get-Item -LiteralPath $Lib).LastWriteTime
    if (Test-Path -LiteralPath $RustBuilt) {
        $marked = (Get-Item -LiteralPath $RustBuilt).LastWriteTime
        if ($marked -gt $built) { $built = $marked }
    }
    return $newest -gt $built
}

function Set-StampFile([string]$Path, [datetime]$Time) {
    $parent = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $parent)) { return }
    if (-not (Test-Path -LiteralPath $Path)) {
        New-Item -ItemType File -Path $Path -Force | Out-Null
    }
    $item = Get-Item -LiteralPath $Path
    if ($item.LastWriteTime -ne $Time) { $item.LastWriteTime = $Time }
}

function Repair-CorrosionStamps([switch]$Force) {
    $cxxExe = Join-Path $BuildDir "corrosion\cxxbridge_v1.0.206\bin\cxxbridge.exe"
    $cxxOut = Join-Path $BuildDir "corrosion\cxxbridge_v1.0.206\bin\cxxbridge"
    if ((Test-Path -LiteralPath $cxxExe) -and -not (Test-Path -LiteralPath $cxxOut)) {
        New-Item -ItemType File -Path $cxxOut -Force | Out-Null
    }

    $cargoStamps = @(
        (Join-Path $BuildDir "cargo-prebuild_gazer_core_ffi"),
        (Join-Path $BuildDir "CMakeFiles\_cargo-build_gazer_core_ffi"),
        (Join-Path $BuildDir "CMakeFiles\_cargo-build_gazer_core_ffi.util")
    )
    if (Test-RustNeedsCargo) {
        foreach ($stamp in $cargoStamps) {
            if (Test-Path -LiteralPath $stamp) { Remove-Item -LiteralPath $stamp -Force }
        }
        return
    }
    if (-not (Test-Path -LiteralPath $Lib)) { return }
    if (-not $Force) {
        $missing = $false
        foreach ($stamp in $cargoStamps) {
            if (-not (Test-Path -LiteralPath $stamp)) { $missing = $true }
        }
        if (-not $missing) { return }
    }
    $libTime = (Get-Item -LiteralPath $Lib).LastWriteTime
    $inputTime = $libTime.AddSeconds(-2)
    Set-StampFile $cargoStamps[0] $inputTime
    Set-StampFile $cargoStamps[1] $inputTime
    Set-StampFile $cargoStamps[2] $libTime
}

function Mark-RustBuilt {
    $newest = Get-NewestRustTime
    if ($newest -eq [datetime]::MinValue) { $newest = Get-Date }
    if (-not (Test-Path -LiteralPath $RustBuilt)) {
        New-Item -ItemType File -Path $RustBuilt -Force | Out-Null
    }
    (Get-Item -LiteralPath $RustBuilt).LastWriteTime = $newest
}

function Get-BuildGazer {
    Get-Process -Name Gazer -ErrorAction SilentlyContinue | Where-Object {
        $path = $null
        try { $path = $_.Path } catch { $path = $null }
        $path -and [string]::Equals($path, $Exe, [System.StringComparison]::OrdinalIgnoreCase)
    }
}

function Stop-BuildGazer {
    $procs = @(Get-BuildGazer)
    if ($procs.Count -eq 0) { return }
    foreach ($proc in $procs) {
        Write-Host "Stopping pid $($proc.Id)"
        Stop-Process -Id $proc.Id -Force
    }
    $deadline = (Get-Date).AddSeconds(5)
    do {
        Start-Sleep -Milliseconds 100
    } while ((@(Get-BuildGazer)).Count -gt 0 -and (Get-Date) -lt $deadline)
    if ((@(Get-BuildGazer)).Count -gt 0) {
        throw "build\Gazer.exe is still running, so the link cannot replace it."
    }
}

function Start-BuildGazer {
    if ($NoRun) {
        Write-Host "Built $Exe"
        return
    }
    if (@(Get-BuildGazer).Count -gt 0) {
        Write-Host "Gazer is already running."
        return
    }
    Write-Host "Starting $Exe"
    Start-Process -FilePath $Exe -WorkingDirectory $BuildDir | Out-Null
}

$Cmake = Find-Tool @(
    "C:\Qt\Tools\CMake_64\bin\cmake.exe",
    "C:\Program Files\CMake\bin\cmake.exe"
) "cmake"
if (-not $Cmake) { throw "cmake not found. Install Qt's CMake or add cmake to PATH." }

$Ninja = Find-Tool @((Read-CacheValue "CMAKE_MAKE_PROGRAM"), "C:\Qt\Tools\Ninja\ninja.exe") "ninja"
if (-not $Ninja) { throw "ninja not found. Expected C:\Qt\Tools\Ninja\ninja.exe." }

$Cxx = Find-Tool @((Read-CacheValue "CMAKE_CXX_COMPILER"), "C:\Qt\Tools\mingw1310_64\bin\c++.exe") "c++"
if (-not $Cxx) { throw "MinGW c++ not found. Expected C:\Qt\Tools\mingw1310_64\bin\c++.exe." }
$MingwBin = Split-Path -Parent $Cxx
$Cc = Join-Path $MingwBin "gcc.exe"
if (-not (Test-Path -LiteralPath $Cc)) { throw "gcc.exe not next to $Cxx" }

$QtPrefix = Read-CacheValue "CMAKE_PREFIX_PATH"
if (-not $QtPrefix -or -not (Test-Path -LiteralPath $QtPrefix)) { $QtPrefix = "C:\Qt\6.11.1\mingw_64" }
if (-not (Test-Path -LiteralPath $QtPrefix)) { throw "Qt prefix not found: $QtPrefix" }
$QtBin = Join-Path $QtPrefix "bin"

$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$Rustup = Join-Path $CargoBin "rustup.exe"
if (-not (Test-Path -LiteralPath $Rustup)) {
    throw "rustup not found. Install it, then open a new terminal:`n  winget install Rustlang.Rustup"
}

$env:PATH = "$CargoBin;$MingwBin;$QtBin;$(Split-Path -Parent $Cmake);$(Split-Path -Parent $Ninja);$env:PATH"

$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
$gnuLib = Join-Path $rustupHome "toolchains\stable-x86_64-pc-windows-msvc\lib\rustlib\x86_64-pc-windows-gnu"
if (-not (Test-Path -LiteralPath $gnuLib)) {
    Write-Host "Adding Rust target x86_64-pc-windows-gnu..."
    & $Rustup target add x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) { throw "rustup target add failed" }
}

$ninjaFile = Join-Path $BuildDir "build.ninja"
if ($Configure -and $SkipConfigure) { $Configure = $false }
if ($Configure -or -not (Test-Path -LiteralPath $ninjaFile)) {
    Write-Host "Configuring..."
    & $Cmake -S $RepoRoot -B $BuildDir -G Ninja `
        "-DCMAKE_BUILD_TYPE=$Configuration" `
        "-DCMAKE_MAKE_PROGRAM=$Ninja" `
        "-DCMAKE_C_COMPILER=$Cc" `
        "-DCMAKE_CXX_COMPILER=$Cxx" `
        "-DCMAKE_PREFIX_PATH=$QtPrefix"
    if ($LASTEXITCODE -ne 0) { throw "CMake configure failed ($LASTEXITCODE)" }
}

Repair-CorrosionStamps
$prevEap = $ErrorActionPreference
$ErrorActionPreference = "Continue"
$dry = & $Ninja -C $BuildDir -n Gazer 2>&1 | ForEach-Object { "$_" }
$dryExit = $LASTEXITCODE
$ErrorActionPreference = $prevEap
if ($dryExit -ne 0) {
    $dry | Write-Host
    throw "ninja -n failed ($dryExit)"
}

$pending = @($dry | Where-Object { $_ -and ($_ -notmatch '^ninja: ') })
if ($pending.Count -eq 0) {
    if ($NoRun) {
        Write-Host "Up to date."
        return
    }
    Start-BuildGazer
    return
}

Stop-BuildGazer
$ErrorActionPreference = "Continue"
& $Ninja -C $BuildDir Gazer
$buildExit = $LASTEXITCODE
$ErrorActionPreference = $prevEap
if ($buildExit -ne 0) { throw "Build failed ($buildExit)" }
if (-not (Test-Path -LiteralPath $Exe)) { throw "Build finished without $Exe" }

Mark-RustBuilt
Repair-CorrosionStamps -Force
Start-BuildGazer
