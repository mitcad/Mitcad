# SPDX-License-Identifier: MIT
# The analysis mesher against every body of the stored reference meshes
# (mitcad#1335 section 16, criterion 2; mitcad#4811, mitcad#5558) on Windows:
# compare-all.sh's run without bash, the same CMake script
# (tools/cli/mesher-reference-test.cmake) on the full set.
#
#   powershell -ExecutionPolicy Bypass -File tools\mesher-reference\compare-all.ps1 -Cli <mitcad-cli.exe> -Work <work folder> [-Seconds 120] [-Reference <folder>] [-Cases <file>]
#
# -Reference sets MITCAD_MESHER_REFERENCE (its backslashes made forward
# slashes, as CMake reads paths); without it the variable as it is. -Cases
# names a file of bodies, one per line, as check-cases.txt (a follow-up's
# group, for example thin-walls.txt, mitcad#5948); without it every body. Each
# body's line and each place it is worse is printed as it is meshed;
# <work folder>\results.tsv gets one line per body. Exit status: 0 when
# every body is no worse than the reference.
param(
  [Parameter(Mandatory = $true)][string]$Cli,
  [Parameter(Mandatory = $true)][string]$Work,
  [int]$Seconds = 300,
  [string]$Reference = '',
  [string]$Cases = '')
$ErrorActionPreference = 'Stop'
if ($Reference -ne '') {
  $env:MITCAD_MESHER_REFERENCE = $Reference.Replace('\', '/')
}
if (-not $env:MITCAD_MESHER_REFERENCE -or -not (Test-Path (Join-Path $env:MITCAD_MESHER_REFERENCE 'index.json'))) {
  Write-Host 'compare-all: MITCAD_MESHER_REFERENCE names no folder with index.json'
  exit 2
}
$script = Join-Path $PSScriptRoot '..\cli\mesher-reference-test.cmake'
$cliPath = (Resolve-Path $Cli).Path.Replace('\', '/')
New-Item -ItemType Directory -Force $Work | Out-Null
$workPath = (Resolve-Path $Work).Path.Replace('\', '/')
$chosen = @()
if ($Cases -ne '') {
  $chosen = @("-DCASES=$((Resolve-Path $Cases).Path.Replace('\', '/'))")
}
& cmake "-DCLI=$cliPath" "-DWORK=$workPath" "-DBODY_TIMEOUT=$Seconds" @chosen -P $script
exit $LASTEXITCODE
