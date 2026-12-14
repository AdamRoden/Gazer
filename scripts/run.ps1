#Requires -Version 5.1
<#
.SYNOPSIS
  Start build\Gazer.exe, rebuilding only what changed.

.DESCRIPTION
  Calls scripts\build-run.ps1. That script configures on first use and then
  lets Ninja compile only stale files.
#>
[CmdletBinding()]
param()

& (Join-Path $PSScriptRoot "build-run.ps1")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
