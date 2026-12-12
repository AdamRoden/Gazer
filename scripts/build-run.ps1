#Requires -Version 5.1
<#
.SYNOPSIS
  Configure, build, and start the local build\Gazer.exe.

.DESCRIPTION
  Uses the Qt 6.11.1 MinGW toolchain and the Ninja already recorded in
  build\CMakeCache.txt. Installs the Rust MinGW target when rustup is present
  but that target is missing. Stops only a Gazer.exe launched from this
  build directory so the link step can replace the file.

.PARAMETER Configuration
  CMake build type. Default: Release

.PARAMETER SkipConfigure
  Incremental compile only. Skip this after a CMakeLists or toolchain change.

.PARAMETER NoRun
  Build and leave the app stopped.

.EXAMPLE
  .\scripts\build-run.ps1
  .\scripts\build-run.ps1 -NoRun
  .\scripts\build-run.ps1 -SkipConfigure
#>
[CmdletBinding()]
param(
    [string]$Configuration = "Release",
    [switch]$SkipConfigure,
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

$Cmake = Find-Tool @(
    "C:\Qt\Tools\CMake_64\bin\cmake.exe",
    "C:\Program Files\CMake\bin\cmake.exe"
) "cmake"
if (-not $Cmake) { throw "cmake not found. Install Qt's CMake or add cmake to PATH." }

$CachedNinja = Read-CacheValue "CMAKE_MAKE_PROGRAM"
$Ninja = Find-Tool @($CachedNinja, "C:\Qt\Tools\Ninja\ninja.exe") "ninja"
if (-not $Ninja) { throw "ninja not found. Expected C:\Qt\Tools\Ninja\ninja.exe." }

$CachedCxx = Read-CacheValue "CMAKE_CXX_COMPILER"
$Cxx = Find-Tool @($CachedCxx, "C:\Qt\Tools\mingw1310_64\bin\c++.exe") "c++"
if (-not $Cxx) { throw "MinGW c++ not found. Expected C:\Qt\Tools\mingw1310_64\bin\c++.exe." }
$MingwBin = Split-Path -Parent $Cxx
$Cc = Join-Path $MingwBin "gcc.exe"
if (-not (Test-Path -LiteralPath $Cc)) { throw "gcc.exe not next to $Cxx" }

$CachedPrefix = Read-CacheValue "CMAKE_PREFIX_PATH"
$QtPrefix = "C:\Qt\6.11.1\mingw_64"
if ($CachedPrefix -and (Test-Path -LiteralPath $CachedPrefix)) { $QtPrefix = $CachedPrefix }
if (-not (Test-Path -LiteralPath $QtPrefix)) { throw "Qt prefix not found: $QtPrefix" }
$QtBin = Join-Path $QtPrefix "bin"

$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$Rustup = Join-Path $CargoBin "rustup.exe"
if (-not (Test-Path -LiteralPath $Rustup)) {
    throw "rustup not found. Install it, then open a new terminal:`n  winget install Rustlang.Rustup"
}

$env:PATH = "$CargoBin;$MingwBin;$QtBin;$(Split-Path -Parent $Cmake);$(Split-Path -Parent $Ninja);$env:PATH"

$gnu = & $Rustup target list --installed
if ($LASTEXITCODE -ne 0) { throw "rustup target list failed" }
if ($gnu -notcontains "x86_64-pc-windows-gnu") {
    Write-Host "==> Adding Rust target x86_64-pc-windows-gnu..." -ForegroundColor Cyan
    & $Rustup target add x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) { throw "rustup target add failed" }
}

Write-Host "==> Stopping build\Gazer.exe..." -ForegroundColor Cyan
Get-Process -Name Gazer -ErrorAction SilentlyContinue | ForEach-Object {
    $path = $null
    try { $path = $_.Path } catch { $path = $null }
    if ($path -and $path.StartsWith($BuildDir, [System.StringComparison]::OrdinalIgnoreCase)) {
        Write-Host "    pid $($_.Id) $path"
        Stop-Process -Id $_.Id -Force
    }
}
Start-Sleep -Milliseconds 400

if (-not $SkipConfigure) {
    Write-Host "==> Configuring..." -ForegroundColor Cyan
    & $Cmake -S $RepoRoot -B $BuildDir -G Ninja `
        "-DCMAKE_BUILD_TYPE=$Configuration" `
        "-DCMAKE_MAKE_PROGRAM=$Ninja" `
        "-DCMAKE_C_COMPILER=$Cc" `
        "-DCMAKE_CXX_COMPILER=$Cxx" `
        "-DCMAKE_PREFIX_PATH=$QtPrefix"
    if ($LASTEXITCODE -ne 0) { throw "CMake configure failed ($LASTEXITCODE)" }
}

Write-Host "==> Building Gazer..." -ForegroundColor Cyan
& $Cmake --build $BuildDir --target Gazer --config $Configuration
if ($LASTEXITCODE -ne 0) { throw "Build failed ($LASTEXITCODE)" }
if (-not (Test-Path -LiteralPath $Exe)) { throw "Build finished without $Exe" }

if ($NoRun) {
    Write-Host "==> Built $Exe" -ForegroundColor Green
    return
}

Write-Host "==> Starting $Exe" -ForegroundColor Green
Start-Process -FilePath $Exe -WorkingDirectory $BuildDir
