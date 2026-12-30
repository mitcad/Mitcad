#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/HeldOwner.hpp app/view/PointPickCueView.cpp app/view/PickListView.cpp app/OcctViewer.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/commands/MoveCommands.cpp
# check-all sources: app/framework/CommandSession.cpp tools/cli
# check-all sources: tools/ui-scripts/repeat-move-face.mitcad-ui tools/ui-scripts/repeat-move-face.json
# Repeat Move/Copy from the view's menu on a selected face of a placed
# component (mitcad#7824, GitHub mitcad/Mitcad#2086), through the real UI: the
# input script tools/ui-scripts/repeat-move-face.mitcad-ui on the design
# mitcad-cli makes from tools/ui-scripts/repeat-move-face.json, in the Floating
# layout and in the Docked one. The panel that starts with Point to Point asks
# for the point under the pointer, which was on the face's highlight freed
# just before. Freed memory is filled (MALLOC_PERTURB_), so that a read of it
# ends the application here rather than finding what was there before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-repeat-move-face-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-repeat-move-face.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICK_RAY=1
export MITCAD_TEST_INPUT=$here/ui-scripts/repeat-move-face.mitcad-ui
"$cli" run "$here/ui-scripts/repeat-move-face.json" --save "$work/start.mitcad" || exit 1
ui_start_display
export MALLOC_PERTURB_=165

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  cp -- "$work/start.mitcad" "$work/$layout.mitcad" || exit 1 # the script saves it
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/$layout.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the input script timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: Move/Copy repeated on a face moves its component and does not crash"
done
ui_finish 'UI Repeat Move/Copy on a selected face'
