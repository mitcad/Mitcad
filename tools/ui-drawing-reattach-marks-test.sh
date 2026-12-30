#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_annotations
# check-all sources: core/model-drawing/src/annotate.rs core/model/src/drawing/annotate_def.rs
# check-all sources: tools/ui-scripts/drawing-reattach-marks.mitcad-ui tools/ui-scripts/drawing-reattach-marks.json
# Re-attach's originals in the hover's violet until each is confirmed in
# orange (mitcad#7753, GitHub mitcad/Mitcad#1964) through the real UI, the
# input script tools/ui-scripts/drawing-reattach-marks.mitcad-ui on the block
# of tools/ui-scripts/drawing-reattach-marks.json: a note, a dimension from a
# corner to an edge, a balloon and a dimension of three references; their
# colors on the sheet at the start and after the first pick; a pick refused,
# another Type, another view, the part changed meanwhile, Esc.
# In both layouts, as the ticket asks: the sheet is painted beside the
# layout's own panel, whose Type starts the marks again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-reattach-marks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-reattach-marks.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-reattach-marks.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-reattach-marks.json" --save "$work/made.mitcad" || exit 1
# No hints in the message band: the hint of the pick refused in step 2 shrank
# the sheet's view as it came and gave the room back as it faded, 6 s later,
# which moved the sheet between the pointer's move and its click in step 4.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[view]\nmessageBandHints=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display

# marks NAME [app arguments]: the script's steps in one layout, on a copy
# of the design in a folder of its own.
marks() {
  local name=$1
  shift
  echo "=== Re-attach's marks, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  cp "$work/made.mitcad" "$files/block.mitcad" || { ui_fail "$name: no copy of the design"; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/block.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the re-attach marks driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the originals marked until each is confirmed"
}

marks Floating --chrome=floating
if ui_layout_part docked; then
  marks Docked --chrome=docked
fi
ui_finish 'UI drawing re-attach marks'
