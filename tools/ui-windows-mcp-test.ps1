# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcp.cpp app/MainWindowMcpUi.cpp app/mcp app/tutorials core/mcp core/ffi/src/mcp.rs tools/cli
# check-all sources: tools/ui-mcp-live.py tools/ui-windows-mcp-test.py
# Live MCP for debugging (mitcad#265) in the build VM (session 0, Mesa;
# tools/ui-windows-lib.ps1): the actual application and the actual bridge,
# mitcad-cli.exe mcp --connect, with the flow Linux and macOS play too.
# The design (tools/ui-mcp-live.py's): a block with a fillet, and a sketch
# F4 whose projection of the block's bottom face no longer matches the face.
#   1. No folder for designs. No other socket can bind the listener's
#      127.0.0.1 port, not even with SO_REUSEADDR (mitcad#945).
#      tools/ui-windows-mcp-test.py: the exact catalog without a folder, an
#      STL sent inline, model_export refused with the sketch open.
#   2. With --mcp-folder: tools/ui-mcp-live.py, whose header lists its steps
#      (idle connections and hostile inputs, the sketch's session, ui_state,
#      ui_select, ui_screenshot, ui_command, document_save, ui_log, ui_guide,
#      model_render, model_import). Then the window's own lines of it: the
#      agent connected and its indicator (mitcad#710), the sketch edited and
#      finished, the selection, the clean-up's preview, the design saved,
#      the agent disconnected.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-mcp-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-mcp'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin

# Run-Python script arguments...: the script's status; its lines are shown.
function Run-Python([string]$Script, [string[]]$Arguments) {
  # Stderr lines are the flow's notes and its failure: shown, not thrown
  # (Windows PowerShell's 'Stop' would end the script at the first one).
  $ErrorActionPreference = 'Continue'
  & python -I (Join-Path $PSScriptRoot $Script) @Arguments 2>&1 | ForEach-Object { Write-Host "$_" }
  return $LASTEXITCODE
}

# Start-Listening name arguments: the application with the design open and
# its listener up. The listener's record is in a folder of this start's own,
# which the app makes private (it must not exist yet); the bridge reads the
# same.
function Start-Listening([string]$Name, [string[]]$Arguments) {
  $env:MITCAD_MCP_DISCOVERY_DIR = Join-Path $script:UiOut "discovery-$Name"
  Remove-Item -Recurse -Force $env:MITCAD_MCP_DISCOVERY_DIR -ErrorAction SilentlyContinue
  Ui-StartApp $Name $Arguments
  Ui-ExpectLog 'MCP live instance:' "the application's MCP listener is up"
  Ui-ExpectLog 'Agent indicator: no agent' 'the agent indicator says the window accepts agents'
  Ui-ExpectLog 'stale.mitcad' 'the design opened'
}

Write-Host '--- A design whose sketch F4 has a projection that no longer follows'
$cli = @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
  ForEach-Object { Join-Path (Split-Path $script:UiApp) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { Ui-Fail "no mitcad-cli.exe beside $($script:UiApp)" }
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = (& python -I (Join-Path $PSScriptRoot 'ui-windows-mcp-test.py') --make-design $cli $work | Select-Object -Last 1)
if ($LASTEXITCODE -ne 0 -or -not $design -or -not (Test-Path $design)) { Ui-Fail 'mitcad-cli did not make the design' }

Write-Host '--- 1. No folder for designs'
Start-Listening 'mcp' @('--open', $design)

# The listener answers an authenticated probe, the same discovery the
# bridge makes, before the bridge starts: under load it may take a while.
$listed = $null
for ($i = 0; $i -lt 150; $i++) {
  # Stderr lines become errors that 'Stop' throws in Windows PowerShell.
  try {
    $listed = & $cli mcp --list-instances 2>$null
    if ($LASTEXITCODE -eq 0 -and @(($listed | ConvertFrom-Json).instances).Count -eq 1) { break }
  } catch {
    Write-Host "note: --list-instances: $_"
  }
  $listed = $null
  Start-Sleep -Milliseconds 200
}
if ($null -eq $listed) { Ui-Fail 'mitcad-cli mcp --list-instances did not list the application in 30 s' }
Write-Host 'ok   the listener answers'

Write-Host '--- No other socket can bind the endpoint (mitcad#945)'
$port = [int]@(((@($listed) -join "`n") | ConvertFrom-Json).instances)[0].port
if ($port -le 0) { Ui-Fail "mitcad-cli mcp --list-instances gave no port: $($listed -join ' ')" }
# The listener's SO_EXCLUSIVEADDRUSE refuses a second bind to its address
# and port also with SO_REUSEADDR, which a plain listener would let through.
foreach ($reuse in @($false, $true)) {
  $other = New-Object System.Net.Sockets.Socket([System.Net.Sockets.AddressFamily]::InterNetwork,
    [System.Net.Sockets.SocketType]::Stream, [System.Net.Sockets.ProtocolType]::Tcp)
  $bound = $false
  try {
    if ($reuse) {
      $other.SetSocketOption([System.Net.Sockets.SocketOptionLevel]::Socket,
        [System.Net.Sockets.SocketOptionName]::ReuseAddress, $true)
    }
    $other.Bind((New-Object System.Net.IPEndPoint([System.Net.IPAddress]::Loopback, $port)))
    $bound = $true
  } catch {
    Write-Host "note: the second bind (SO_REUSEADDR $reuse) was refused: $($_.Exception.Message)"
  } finally {
    $other.Close()
  }
  if ($bound) { Ui-Fail "another socket bound 127.0.0.1:$port (SO_REUSEADDR $reuse) while MitCad listens" }
  Write-Host "ok   another socket cannot bind 127.0.0.1:$port (SO_REUSEADDR $reuse)"
}

Write-Host '--- The catalog, an inline import and a refused export, without a folder'
if ((Run-Python 'ui-windows-mcp-test.py' @($cli, $design)) -ne 0) { Ui-Fail 'live MCP without a folder failed (above)' }
if (Ui-Crashed) { Ui-Fail 'the application ended during the checks without a folder' }

Write-Host '--- 2. The live debugging flow, with a folder for designs'
Start-Listening 'mcp-live' @('--mcp-folder', $work, '--open', $design)
Ui-Mark
if ((Run-Python 'ui-mcp-live.py' @($cli, $design)) -ne 0) { Ui-Fail 'the live MCP flow failed (above)' }
if (Ui-Crashed) { Ui-Fail 'the application ended during the live MCP flow' }
Ui-ExpectNew 'Agent connected' 'the window said an agent was connected'
Ui-ExpectNew 'Agent indicator: connected: mitcad-live-debug' 'the agent indicator named the client'
Ui-ExpectNew 'Editing sketch F4 (Sketch2)' 'the window edited the sketch'
Ui-ExpectNew 'MCP: an agent ran sketch.add_line in sketch F4' 'the log says what the agent ran'
Ui-ExpectNew 'Selected: 1 sketch curve, 1 sketch point' 'the window selected the curve and the point'
# The shown warning names no curves (mitcad#1612); the highlights line names
# the one the clean-up removes.
Ui-ExpectNew 'Preview Clean Up Stale Projections: ok, warning: 1 stale curve removed: a curve;' "the clean-up's preview and its warning"
Ui-ExpectNew 'Preview highlights: removed c8;' "the clean-up's highlights"
Ui-ExpectNew 'Sketch finished' 'the window finished the sketch'
Ui-ExpectNew ('Saved ' + $design.Replace('\', '/')) 'the window saved the design'
Ui-ExpectNew 'Agent disconnected' "the bridge's end disconnected the agent"
Ui-ExpectNew 'Agent indicator: no agent' 'the agent indicator says no agent again'

Ui-Finish 'UI Windows live MCP test'
