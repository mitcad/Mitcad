#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MenuKeepOpen.cpp app/framework/MenuKeepOpen.hpp app/MainWindow.cpp
# check-all sources: app/MainWindowSelection.cpp app/framework/Ribbon.cpp
# check-all sources: tools/ui-scripts/selection-filters-menu.mitcad-ui tools/ui-scripts/panel-message-top.json tools/cli
# The Selection Filters menu stays open while its rows are ticked and
# unticked (mitcad#5424, Cloud report #2078) through the real UI, on a cube
# that mitcad-cli makes, in the Docked and the Floating layout, each a run
# of its own:
#   1. tools/ui-scripts/selection-filters-menu.mitcad-ui opens the SELECT
#      group's menu and its Selection Filters with the keyboard and chooses
#      Edges with Return: Edges off, the menu still open. The script stays.
#   2. Real pointer clicks (xdotool) on the open menu's rows: Bodies ticked,
#      Faces unticked, each with the menu still open.
#   3. Unrestricted: every filter on, the menu still open.
#   4. The keyboard: Down to Bodies, Return unticks it, Space ticks it, the
#      menu still open.
#   5. Faces unticked by a click, then Select All Filters ticks it again;
#      the menu still open.
#   6. Esc closes the menu.
# The filters' lines ("Selection filter Bodies: on") are those the rows
# logged before, one per click; the menu logs "Menu Selection Filters
# hidden" when it closes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-filters-menu-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selection-filters-menu.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/part.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
export MITCAD_TEST_WORK=$work
ui_start_display

# since <regex>: the log's lines since the mark that match.
since() { tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -cE -- "$1" || true; }

# still_open <what>: the menu has not closed since the mark.
still_open() {
  [ "$(since '^Menu Selection Filters hidden$')" = 0 ] || ui_fail "$1: the Selection Filters menu closed"
  echo "ok   $1: the menu is still open"
}

# run <layout>: the whole check in the Docked or Floating layout.
run() {
  local chrome=$1
  MITCAD_TEST_INPUT=$here/ui-scripts/selection-filters-menu.mitcad-ui \
    ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/part.mitcad"
  for _ in $(seq 1 600); do
    grep -q '^TestDriver: \(done\|FAIL\)' "$UI_LOG" && break
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  grep -q '^TestDriver: done .*staying' "$UI_LOG" ||
    { cat "$UI_LOG" >&2; ui_fail "$chrome: the script did not reach its end ($(grep -m1 'TestDriver: FAIL' "$UI_LOG"))"; }
  # Anchored: the driver's own line for the script's wait-log names it too.
  UI_MARK=0
  [ "$(since '^Selection filter Edges: off$')" = 1 ] || ui_fail "$chrome: Return on Edges did not untick it"
  echo "ok   $chrome: Return on Edges unticks it"
  still_open "$chrome: after Return on Edges"

  # 2. Two rows clicked with the pointer.
  ui_step "$chrome: click Bodies" ui_click_logged 'Menu Selection Filters row Bodies'
  ui_expect_new 'Selection filter Bodies: on' "$chrome: a click on Bodies ticks it"
  ui_step "$chrome: click Faces" ui_click_logged 'Menu Selection Filters row Faces'
  ui_expect_new 'Selection filter Faces: off' "$chrome: a click on Faces unticks it"
  still_open "$chrome: after two clicks"

  # 3. Unrestricted.
  ui_step "$chrome: click Unrestricted" ui_click_logged 'Menu Selection Filters row Unrestricted'
  ui_expect_new 'Selection filters: unrestricted' "$chrome: Unrestricted turns every filter on"
  still_open "$chrome: after Unrestricted"

  # 4. The keyboard from Unrestricted: Down over Only to Bodies.
  ui_mark
  ui_step "$chrome: Down, Down, Return" ui_key Down Down Return
  ui_expect_new 'Selection filter Bodies: off' "$chrome: Return on Bodies unticks it"
  ui_step "$chrome: Space" ui_key space
  ui_expect_new 'Selection filter Bodies: on' "$chrome: Space on Bodies ticks it"
  still_open "$chrome: after Return and Space"

  # 5. Select All Filters.
  ui_mark
  ui_step "$chrome: click Faces again" ui_click_logged 'Menu Selection Filters row Faces'
  ui_expect_new 'Selection filter Faces: off' "$chrome: Faces unticked again"
  ui_mark
  ui_step "$chrome: click Select All Filters" ui_click_logged 'Menu Selection Filters row Select All Filters'
  ui_expect_new 'Selection filter Faces: on' "$chrome: Select All Filters ticks Faces"
  still_open "$chrome: after Select All Filters"

  # 6. Esc closes it.
  ui_mark
  ui_step "$chrome: Esc" ui_key Escape
  ui_expect_new 'Menu Selection Filters hidden' "$chrome: Esc closes the menu"
  ui_key Escape
  ui_crashed && ui_fail "$chrome: MitCad ended during the test"
  ui_stop_app
}

if ui_layout_part docked; then
  run docked
fi
run floating
ui_finish 'UI Selection Filters menu stays open'
