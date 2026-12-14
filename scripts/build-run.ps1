#Requires -Version 5.1
<#
.SYNOPSIS
  Build only what changed, then start build\Gazer.exe.

.DESCRIPTION
  Configures the Qt MinGW tree when build\build.ninja is missing. Ninja then
  recompiles stale outputs and relinks only when one of those outputs changed.
  An up-to-date tree starts the app without compiling.

.PARAMETER Configuration
  CMake build type used when configuring. Default: Release

.PARAMETER Configure
  Run CMake even when build\build.ninja already exists.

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
    [switch]$NoRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$BuildDir = Join-Path $RepoRoot "build"
$Exe = Join-Path $BuildDir "Gazer.exe"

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

$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$Rustup = Join-Path $CargoBin "rustup.exe"
if (-not (Test-Path -LiteralPath $Rustup)) {
    throw "rustup not found. Install it, then open a new terminal:`n  winget install Rustlang.Rustup"
}

$env:PATH = "$CargoBin;$MingwBin;$(Join-Path $QtPrefix 'bin');$(Split-Path -Parent $Cmake);$(Split-Path -Parent $Ninja);$env:PATH"

$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
$hasGnu = $false
$toolchainRoot = Join-Path $rustupHome "toolchains"
if (Test-Path -LiteralPath $toolchainRoot) {
    foreach ($toolchain in (Get-ChildItem -LiteralPath $toolchainRoot -Directory)) {
        if (Test-Path -LiteralPath (Join-Path $toolchain.FullName "lib\rustlib\x86_64-pc-windows-gnu")) {
            $hasGnu = $true
        }
    }
}
if (-not $hasGnu) {
    Write-Host "Adding Rust target x86_64-pc-windows-gnu..."
    & $Rustup target add x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) { throw "rustup target add failed" }
}

$ninjaFile = Join-Path $BuildDir "build.ninja"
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
Start-BuildGazer
