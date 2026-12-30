#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/AxisLetters.cpp app/view/AxisLetters.hpp
# check-all sources: app/view/ViewCube.cpp app/view/ViewGlState.hpp app/WindowManager.cpp app/DocumentFrame.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/MainWindowStart.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/recent-designs-redraw.mitcad-ui tools/cli
# A recent design opened beside others, one of them with unsaved changes
# (mitcad#7300, GitHub mitcad/Mitcad#2024), by the driver script
# tools/ui-scripts/recent-designs-redraw.mitcad-ui: File › Open Recent, the
# Start page's card, a design open already, the tabs, an ordinary open and
# Open in the current window with its save question. Every view draws again
# what it drew, with the axes' letters, and the edited design keeps its
# changes, its mark and its undo history.
#
# The Floating pass draws the axes' letters as pictures, as on the reported
# driver (Windows, Intel's OpenGL 4.3; MITCAD_VIEWPORT_AXIS_LETTERS=pictures),
# the Docked one as OCCT's text, the default here. Both draw in software:
# they say nothing of the reported driver itself, whose run is recorded on
# such a computer (app/command-notes/axis-letters.md).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-recent-designs-redraw-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-recent-designs-redraw.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
# A box each, of another height, so that each view shows another picture.
height=10
for name in a b c d e; do
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0], "length": 20, "width": 10, "height": %s, "operation": "new_body"}}]\n' \
    "$height" > "$work/$name.json"
  "$cli" run "$work/$name.json" --save "$work/redraw-$name.mitcad" > "$work/cli-$name.log" 2>&1 ||
    { cat "$work/cli-$name.log" >&2; ui_fail "mitcad-cli could not make redraw-$name"; exit 1; }
  height=$((height + 20))
done
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
export MITCAD_TEST_INPUT=$here/ui-scripts/recent-designs-redraw.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  if [ "$chrome" = floating ]; then
    letters=pictures
    export MITCAD_VIEWPORT_AXIS_LETTERS=pictures
  else
    letters=text
    unset MITCAD_VIEWPORT_AXIS_LETTERS
  fi
  # A new user's settings: none that the run before left.
  mkdir -p "$UI_CONFIG/Mitcad"
  : > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --chrome="$chrome" --open "$work/redraw-a.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: MitCad failed"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$chrome: a failed driver step"; exit 1; }
  ui_expect_log 'TestDriver: quit' "$chrome: every view drew again and the edited design kept its changes"
  ui_expect_log "axis letters as $letters" "$chrome: the axes' letters drawn as $letters"
done
ui_finish 'UI recent designs opened beside an edited one'
