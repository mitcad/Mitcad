#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewController.cpp app/framework/TestDriverWindowFit.cpp
# check-all sources: app/framework/CachePreferences.cpp app/files/RemotePreferences.cpp app/files/Print3d.cpp
# check-all sources: app/update/UpdatePreferences.cpp app/materials/TexturePreferences.cpp app/mcp/AgentFolders.cpp
# check-all sources: app/agent/ChatPreferences.cpp app/sketch/FontFiles.cpp app/library/SupplierPreferences.cpp
# check-all sources: app/view/NavigationPreferences.hpp tools/ui-scripts/preferences-mnemonics.mitcad-ui
# check-all sources: app/cloud/CloudPreferences.cpp app/cloud/CloudConsent.cpp
# Preferences' shortcut letters (mitcad#3068) through the real UI, the input
# script tools/ui-scripts/preferences-mnemonics.mitcad-ui: every page opened
# by its command, and on each no two visible labels or buttons with the same
# mnemonic (Alt+N once went to Icon size and Convergence on Display in
# turn). Run in the Floating layout (Browser background and Rows at most on
# Display) and in the Docked one (Layout's note and the controls only
# Docked shows). MitCad Cloud's and Links' pages too: the Cloud is
# available by default (mitcad#3094).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-preferences-mnemonics-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/preferences-mnemonics.mitcad-ui
PAGES=(General Navigation Display Cache Git Updates "3D Print" Diagnostics Textures "AI Assistants" Fonts Sketch
  Suppliers Assembly "MitCad Cloud" Links)

# run_pages chrome: the script in that layout, each page checked.
run_pages() {
  echo "--- the $1 layout"
  ui_start_app --ui=qt --no-mcp --chrome="$1"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "preferences mnemonics driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  local page
  for page in "${PAGES[@]}"; do
    ui_expect_log "Preferences opened: $page, " "$1: the $page page opened"
  done
  local checked
  checked=$(grep -c 'TestDriver: mnemonics unique: ' "$UI_LOG")
  [ "$checked" = "${#PAGES[@]}" ] || ui_fail "$1: $checked of ${#PAGES[@]} pages checked"
  echo "ok   $1: each shortcut letter once on all ${#PAGES[@]} pages"
  ui_expect_log 'TestDriver: done' "$1: the script ran to its end"
}

ui_start_display
run_pages floating
run_pages docked
ui_finish 'UI preferences mnemonics'
