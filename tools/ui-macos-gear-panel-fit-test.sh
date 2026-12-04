#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp app/commands/GearCommands.cpp
# check-all sources: app/commands/PlaceInputs.cpp app/MainWindow.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/gear-panel-fit.mitcad-ui
# The Gear panel's controls whole and reachable (mitcad#2990, GitHub
# mitcad/Mitcad#993) in the Qt frontend on macOS, as
# tools/ui-gear-panel-fit-test.sh on Linux: the shared steps
# tools/ui-scripts/gear-panel-fit.mitcad-ui in a new design, Floating and
# Docked in English, then Floating in Spanish: Gear placed on the XY plane
# with two reference distances, each of its fourteen types picked by its
# icon, then in a 1024 x 520 window Profile Shift scrolled into view and
# typed and OK clicked under the scrolled inputs. No Gear panel's input is
# ever logged clipped; Profile Shift lies within the page's view, and in
# the Floating card the page scrolls.
# Usage: tools/ui-macos-gear-panel-fit-test.sh <app> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
  echo "usage: $0 <app> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${2:-ui-macos-gear-panel-fit}"
UI_TIMEOUT=300
mkdir -p "$UI_OUT/files"

# fit name layout [app arguments]: the script in that layout, then its
# checks.
fit() {
  local name=$1 layout=$2 run=$3 lines view top bottom range y
  shift 3
  echo "=== $name"
  MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 \
    MITCAD_TEST_INPUT=$here/ui-scripts/gear-panel-fit.mitcad-ui \
    ui_run_app "gear-panel-fit-$run" --ui=qt --no-recovery --no-mcp "--chrome=$layout" "$@"
  ui_expect_log 'Added gear [(]Spur[)], 20 teeth, module 2' "$name: OK under the scrolled inputs adds the gear"
  ui_expect_log 'TestDriver: done' "$name: every type icon clicked, the form scrolled"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed driver assertion"
  # No label, field, selection button or icon of the Gear panel cut, at
  # any time.
  if grep -E '^Panel [^ ]+ inputs clipped: ' "$UI_LOG_FILE" | LC_ALL=C sort -u | sed 's/^/     /' | grep .; then
    ui_fail "$name: an input of the Gear panel is clipped"
  elif grep -qE '^Panel [^ ]+ inputs: none clipped$' "$UI_LOG_FILE"; then
    ui_pass "$name: no input of the Gear panel clipped"
  else
    ui_fail "$name: the Gear panel's inputs were never checked"
  fi
  # The low window: from the last type picked (Spur) to the gear added.
  lines=$(awk '/^(Gear|Engranaje): (Type|Tipo) = / { buffer = "" } { buffer = buffer $0 "\n" }
    /Added gear \(Spur\)/ { printf "%s", buffer; exit }' "$UI_LOG_FILE")
  view=$(printf '%s\n' "$lines" | grep -E '^Panel [^ ]+ view y -?[0-9]+ to -?[0-9]+, ' | tail -1)
  top=$(printf '%s\n' "$view" | sed -nE 's/^Panel [^ ]+ view y (-?[0-9]+) to .*/\1/p')
  bottom=$(printf '%s\n' "$view" | sed -nE 's/^Panel [^ ]+ view y -?[0-9]+ to (-?[0-9]+),.*/\1/p')
  range=$(printf '%s\n' "$view" | sed -nE 's/.*, scrolled -?[0-9]+ of ([0-9]+).*/\1/p')
  y=$(printf '%s\n' "$lines" | grep -E '^Panel [^ ]+ input profile_shift at -?[0-9]+,-?[0-9]+$' | tail -1 |
    sed -nE 's/.* at -?[0-9]+,(-?[0-9]+)$/\1/p')
  if [ -z "$top" ] || [ -z "$bottom" ] || [ -z "$y" ]; then
    ui_fail "$name: the page's view or Profile Shift's place was not logged in the low window"
    return
  fi
  echo "     $view"
  if [ "$y" -ge "$top" ] && [ "$y" -le "$bottom" ]; then
    ui_pass "$name: Profile Shift at y $y, within the page's view (y $top to $bottom)"
  else
    ui_fail "$name: Profile Shift at y $y, outside the page's view (y $top to $bottom)"
  fi
  if [ "$layout" = floating ]; then
    if [ "${range:-0}" -gt 0 ]; then
      ui_pass "$name: the Floating page scrolls ($range px)"
    else
      ui_fail "$name: the Floating page did not scroll in the 1024 x 520 window (the form is no longer higher than its card)"
    fi
  fi
}

fit "Floating" floating 1
fit "Docked" docked 2
fit "Floating, Spanish" floating 3 --language=es
ui_expect_log '^Command Engranaje started$' "Floating, Spanish: the panel in Spanish"
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: the Gear panel'"'"'s controls whole and reachable, Floating and Docked'
