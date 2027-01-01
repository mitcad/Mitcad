#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamMachinesDialog.cpp app/cam/CamMachinesDialog.hpp
# check-all sources: core/cam/src/my_post core/model-cam/src/document/cam/my_post.rs core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-post-editor.mitcad-ui tools/ui-scripts/cam-post-compare.json
# The post editor's rows, the generic post and post files (GitHub #1977),
# the input script tools/ui-scripts/cam-post-editor.mitcad-ui on a router on
# grbl with an outside contour (tools/ui-scripts/cam-post-compare.json), in
# the Floating and the Docked layout: a post started from Generic G-code with
# its settings and lines edited and shown again, a newer MitCad's post file
# refused, a post file imported as the machine's controller, exported again
# and posted with.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-post-editor-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-post-editor.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-post-editor.mitcad-ui
ui_start_display

# editor NAME LAYOUT: the script's steps in one layout, on a new copy of the
# design in a folder of its own, and the files it wrote.
editor() {
  local name=$1 files=$WORK/$2
  echo "=== The post editor, $name"
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_CAM_LIBRARY_DIR=$files/cam-library
  "$CLI" run "$here/ui-scripts/cam-post-compare.json" --save "$files/router.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  # The post files to import: what the program shows of it, and one from a
  # MitCad that does not exist yet.
  cat > "$files/shared.json" <<'POST'
{"format": "mitcad-cam-post", "revision": 2, "version": 1, "name": "Shared post", "base": "generic",
 "milling": {"extension": "tap", "comment_style": "semicolon", "realtime_commands": false,
  "arcs": false, "full_circles": true, "canned_cycles": "modal", "tool_length_offset": false,
  "start": ["%"], "header": ["G90 G94 G17", "{units}", "{work_offset}"],
  "tool_change": ["T{tool} M6"], "manual_first": ["T{tool} M6"], "manual_change": ["T{tool} M6"],
  "change_position": {"kind": "none"}, "length_offset": [], "pause": ["M0"],
  "spindle_cw": "S{rpm} M3", "spindle_ccw": null, "spindle_off": ["M5"], "spindle_waits": false,
  "coolant_off": "M9", "flood": "M8", "mist": null, "air": null, "dwell": "G4 P{seconds}",
  "park": [], "program_end": ["M30"], "footer": [], "line_number_start": 10, "line_number_step": 10,
  "numbers": {"length_mm": 3, "length_inch": 4, "feed_mm": 1, "feed_inch": 2, "point": false},
  "drilling": {"drill": ["G181 X{x} Y{y} Z{z} F{feed}"]},
  "operation_start": ["M100 P{tool} S{rpm}"], "operation_end": ["(Done: T{tool})", "M101 P{tool}"]}}
POST
  sed 's/"revision": 2/"revision": 999/' "$files/shared.json" > "$files/newer.json"
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$files/router.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the post editor driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: edited, shown again, refused, imported, exported and posted"
  # The program by the post's own lines, and the exported file.
  for line in 'M100 P1 S18000' '; Done: T1' 'M101 P1' M30; do
    grep -qxF "$line" "$files/setup.tap" || ui_fail "$name: the program has no line $line"
  done
  grep -qE '^G[23] ' "$files/setup.tap" && ui_fail "$name: the program has arcs"
  grep -qF '"G181 X{x} Y{y} Z{z} F{feed}"' "$files/exported.json" ||
    ui_fail "$name: the exported post does not hold its drilling line"
  cmp "$files/exported.json" "$(find "$files/cam-library" -name shared.json -print -quit)" ||
    ui_fail "$name: the exported post is not the library's file"
}

editor "Floating" floating
if ui_layout_part docked; then
  editor "Docked" docked
fi
ui_finish "UI CAM post editor: every row, the generic post and post files in both layouts"
