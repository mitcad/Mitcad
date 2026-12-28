#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/files/MainWindowFiles.cpp app/framework/CacheDiagnostics.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/resources/layout/default.json
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/status-items.mitcad-ui
# check-all sources: tools/ui-scripts/manage-commands.json
# The Docked status bar's three items in either layout (mitcad#2864, GitHub
# mitcad/Mitcad#919) through the real UI, in the Floating and the Docked
# layout, each with a fresh profile (Open in the current window), running
# the shared input script tools/ui-scripts/status-items.mitcad-ui (also run
# by tools/ui-windows-status-items-test.ps1 and
# tools/ui-macos-status-items-test.sh) on two boxes that mitcad-cli makes:
# Recompute All's summary in the message band and the history (no feature
# evaluated too), View › Message History with the band full, faded (the
# summary, a hint, leaves no stub: mitcad#3203), cleared by another design,
# and Help › Diagnostics with the renderer the 3D view logged.
# Docked: the status bar's history button is still there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-status-items-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-status-items.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/status-items.mitcad-ui
"$cli" run "$here/ui-scripts/manage-commands.json" --save "$work/boxes.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
"$cli" run "$here/ui-scripts/manage-commands.json" --save "$work/other.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
CONF=$UI_CONFIG/Mitcad/Mitcad.conf

ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout"
  mkdir -p "$(dirname "$CONF")"
  : > "$CONF"
  ui_open_in_current_window
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$layout" --open "$work/boxes.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$layout: the status items driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$layout: the status items driver failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: Recompute All's summary, Message History, Diagnostics"
  grep -E '^(Recomputed |Message history: [0-9]+ entries|Diagnostics graphics: |OpenGL renderer: )' "$UI_LOG" |
    sed 's/^/     /'
  if [ "$layout" = docked ]; then
    ui_expect_log 'Message history button at' "docked: the status bar's history button is still there"
  fi
done

ui_finish 'UI status items test'
