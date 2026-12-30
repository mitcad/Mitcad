#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-icon-rows.mitcad-ui tools/ui-scripts/extrude-icon-rows.json
# Extrude's Extent, Direction and Start as rows of icon buttons
# (mitcad#4784) through the real UI, the input script
# tools/ui-scripts/extrude-icon-rows.mitcad-ui, in the Docked and the
# Floating layout, on a block with a free rectangle beside it that
# mitcad-cli makes (tools/ui-scripts/extrude-icon-rows.json):
#   - qt-choice chooses an icon row's option by its label, as it chose the
#     drop-down's, and expect-choice-text reads the pressed button;
#   - a sketch profile's Start shows Profile Plane, Offset and Object, a
#     body face's only Profile Plane and Offset (a chosen Object set back
#     to Profile Plane), the sketch profile's all three again;
#   - no icon button is cut off by the panel;
#   - Extent's four buttons and Start's three each in one line beside
#     their labels (mitcad#4845: Extent went three beside the label and one
#     alone under them in the 300 px Docked panel; mitcad#6089: Manual
#     Profile Selection no longer widens the labels' column, so that all
#     four fit beside it), and every other row beside its label too.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-icon-rows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-icon-rows.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-icon-rows.mitcad-ui

"$cli" run "$here/ui-scripts/extrude-icon-rows.json" --save "$work/block.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the block'; }
ui_start_display

# The centre x,y of the last logged place of Extrude's icon button <input>=<option>.
icon_at() {
  grep -E "^Panel Extrude input $1 at -?[0-9]+,-?[0-9]+\$" "$UI_LOG" | tail -1 | sed -E 's/.* at (-?[0-9]+,-?[0-9]+)$/\1/'
}

for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  echo "--- The $layout layout"
  ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad" --chrome=$layout
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "extrude icon rows driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Chrome: $layout (--chrome" "the $layout layout"
  ui_expect_log "Qt choice: clicked icon button 'To Object' in 'input_extent'" "qt-choice clicked an icon button"
  ui_expect_log 'Panel Extrude options start: Profile Plane | Offset | Object' 'a sketch profile offers three starts'
  ui_expect_log 'Panel Extrude options start: Profile Plane | Offset' 'a body face offers two starts'
  ui_expect_log 'Extrude: Start set back to Profile Plane' 'the chosen Object set back for the face'
  ui_expect_log 'TestDriver: done' "Extrude's icon rows ($layout)"
  # Where the rows went (mitcad#4845, mitcad#6089): Extent's buttons on one
  # line from Start's first button's place (beside the label, in the
  # fields' column); Start's buttons on one line beside its label.
  distance=$(icon_at extent=distance)
  to_next=$(icon_at extent=to_next)
  plane=$(icon_at start=profile_plane)
  offset=$(icon_at start=offset)
  if [ -z "$distance" ] || [ -z "$to_next" ] || [ -z "$plane" ] || [ -z "$offset" ]; then
    ui_fail "the Extent and Start buttons' places were not logged ($layout)"
  elif [ "${distance#*,}" != "${to_next#*,}" ]; then
    ui_fail "Extent's buttons wrap into a second line ($layout: Distance at $distance, To Next at $to_next)"
  elif [ "${distance%,*}" -ne "${plane%,*}" ]; then
    ui_fail "Extent's buttons are not beside its label ($layout: Distance at $distance, Start's Profile Plane at $plane)"
  elif [ "${plane#*,}" != "${offset#*,}" ]; then
    ui_fail "Start's buttons wrap into a second line ($layout: Profile Plane at $plane, Offset at $offset)"
  else
    echo "ok   Extent and Start each in one line beside its label ($layout)"
  fi
done

ui_finish "UI Extrude's Extent, Direction and Start as icon rows"
