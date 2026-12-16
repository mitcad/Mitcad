# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcpUi.cpp app/mcp/LiveServer.cpp app/framework/Ribbon.cpp core/mcp/src/ui_context.rs core/ffi/src/mcp.rs tools/ui-mcp-context.py tools/ui-mcp-live.py
# The working context for controllers over live MCP (mitcad#4989) on
# Windows, as tools/ui-mcp-context-test.sh does on Linux: the shared flow
# tools/ui-mcp-context.py through the actual bridge, mitcad-cli.exe mcp
# --connect, Floating and Docked: the resource mitcad://ui-context
# subscribed and read, no update for the same context, none for a
# connection without the token, Solid and Assembly, a sketch with a command
# panel in it, Finish Sketch and Cancel Sketch back on the tab shown before,
# a 3D sketch, unsubscribing, another design, the first one replaced, and a
# reconnected bridge.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-mcp-context-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-mcp-context'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin

$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$flow = Join-Path $PSScriptRoot 'ui-mcp-context.py'

foreach ($layout in @(@('Floating', 'floating'), @('Docked', 'docked'))) {
  $name = $layout[0]
  $chrome = $layout[1]
  Write-Host "--- The working context over live MCP, $name"
  $work = Join-Path $script:UiOut "files-$chrome"
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = (& python -I $flow --make-design $cli $work | Select-Object -Last 1)
  if ($LASTEXITCODE -ne 0 -or -not $design -or -not (Test-Path $design)) { Ui-Fail "${name}: mitcad-cli did not make the design" }
  # The listener's record in a folder of this run's own, which the app makes
  # private (it must not exist yet); the bridge reads the same.
  $env:MITCAD_MCP_DISCOVERY_DIR = Join-Path $script:UiOut "discovery-$chrome"
  Remove-Item -Recurse -Force $env:MITCAD_MCP_DISCOVERY_DIR -ErrorAction SilentlyContinue
  Ui-StartApp "mcp-context-$chrome" @("--chrome=$chrome", '--mcp-folder', $work, '--open', $design)
  Ui-ExpectLog 'MCP live instance:' "${name}: the application's MCP listener is up"
  # Stderr lines are the flow's notes and its failure: shown, not thrown
  # (Windows PowerShell's 'Stop' would end the script at the first one).
  $ErrorActionPreference = 'Continue'
  try {
    $output = & python -I $flow $cli $design 2>&1 | ForEach-Object { "$_" }
    $status = $LASTEXITCODE
  } finally {
    $ErrorActionPreference = 'Stop'
  }
  $output | ForEach-Object { Write-Host $_ }
  if ($status -ne 0) { Ui-Fail "${name}: the working context flow failed (above)" }
  if (Ui-Crashed) { Ui-Fail "${name}: the application ended during the flow" }
  Ui-StopApp
}

Ui-Finish 'UI Windows live MCP working context test'
