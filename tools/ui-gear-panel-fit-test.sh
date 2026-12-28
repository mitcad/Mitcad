#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp app/commands/GearCommands.cpp
# check-all sources: app/commands/PlaceInputs.cpp app/MainWindow.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/gear-panel-fit.mitcad-ui
# The Gear panel's controls whole and reachable (mitcad#2990, GitHub
# mitcad/Mitcad#993) through the real UI, the shared input script
# tools/ui-scripts/gear-panel-fit.mitcad-ui (also run by
# tools/ui-windows-gear-panel-fit-test.ps1 and
# tools/ui-macos-gear-panel-fit-test.sh), in a new design, Floating and
# Docked in English, then Floating in Spanish: each of Gear's fourteen
# types picked by its icon (an icon past the panel's right edge would take
# no click), the last, Spur, placed on the XY plane with two reference
# distances, then in a 1024 x 520 window Profile Shift scrolled into view
# and typed and OK clicked under the scrolled inputs. No Gear panel's input
# is ever logged clipped ("Panel <command> inputs clipped: ..."): no label,
# field, selection button or type icon cut; Profile Shift lies within the
# page's view ("Panel <command> view y A to B"), and in the Floating card the page
# scrolls (its scroll range above 0).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-gear-panel-fit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-gear-panel-fit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/gear-panel-fit.mitcad-ui
ui_start_display

# fit name layout [app arguments]: the script in that layout, to its end,
# then its checks.
fit() {
  local name=$1 layout=$2 lines view top bottom range y
  shift 2
  echo "=== $name"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the Gear panel driver timed out"
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the Gear panel driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'Added gear (Spur), 20 teeth, module 2' "$name: OK under the scrolled inputs adds the gear"
  ui_expect_log 'TestDriver: done' "$name: every type icon clicked, the form scrolled"
  # No label, field, selection button or icon of the Gear panel cut, at
  # any time.
  if grep -E '^Panel [^ ]+ inputs clipped: ' "$UI_LOG" | LC_ALL=C sort -u | sed 's/^/     /' | grep .; then
    ui_fail "$name: an input of the Gear panel is clipped"
  fi
  grep -qE '^Panel [^ ]+ inputs: none clipped$' "$UI_LOG" || ui_fail "$name: the Gear panel's inputs were never checked"
  echo "ok   $name: no input of the Gear panel clipped"
  # The low window: from the last type picked (Spur) to the gear added.
  lines=$(awk '/^(Gear|Engranaje): (Type|Tipo) = / { buffer = "" } { buffer = buffer $0 "\n" }
    /Added gear \(Spur\)/ { printf "%s", buffer; exit }' "$UI_LOG")
  view=$(printf '%s\n' "$lines" | grep -E '^Panel [^ ]+ view y -?[0-9]+ to -?[0-9]+, ' | tail -1)
  [ -n "$view" ] || ui_fail "$name: the page's view was not logged in the low window"
  echo "     $view"
  top=$(printf '%s\n' "$view" | sed -nE 's/^Panel [^ ]+ view y (-?[0-9]+) to .*/\1/p')
  bottom=$(printf '%s\n' "$view" | sed -nE 's/^Panel [^ ]+ view y -?[0-9]+ to (-?[0-9]+),.*/\1/p')
  range=$(printf '%s\n' "$view" | sed -nE 's/.*, scrolled -?[0-9]+ of ([0-9]+).*/\1/p')
  y=$(printf '%s\n' "$lines" | grep -E '^Panel [^ ]+ input profile_shift at -?[0-9]+,-?[0-9]+$' | tail -1 |
    sed -nE 's/.* at -?[0-9]+,(-?[0-9]+)$/\1/p')
  [ -n "$y" ] || ui_fail "$name: Profile Shift's place was not logged in the low window"
  { [ "$y" -ge "$top" ] && [ "$y" -le "$bottom" ]; } ||
    ui_fail "$name: Profile Shift at y $y, outside the page's view (y $top to $bottom)"
  echo "ok   $name: Profile Shift at y $y, within the page's view (y $top to $bottom)"
  if [ "$layout" = floating ]; then
    [ "${range:-0}" -gt 0 ] ||
      ui_fail "$name: the Floating page did not scroll in the 1024 x 520 window (the form is no longer higher than its card)"
    echo "ok   $name: the Floating page scrolls ($range px)"
  fi
}

fit "Floating" floating
if ui_layout_part docked; then
  fit "Docked" docked
fi
fit "Floating, Spanish" floating --language=es
ui_expect_log 'Command Engranaje started' "Floating, Spanish: the panel in Spanish"
ui_finish 'UI Gear panel fit'
