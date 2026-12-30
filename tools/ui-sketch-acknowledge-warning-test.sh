#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/PaletteWarnings.cpp app/sketch/SketchPalette.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/SketchModel.cpp app/browser app/MainWindowSketchCancel.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/acknowledged_warnings.rs core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/project-again-successor.json tools/ui-scripts/sketch-acknowledge-warning.mitcad-ui
# Acknowledge Warning in the Sketch Palette (mitcad#3956, GitHub
# mitcad/Mitcad#1358) through the real UI, the shared input script
# tools/ui-scripts/sketch-acknowledge-warning.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/project-again-successor.json), in the
# Floating and the Docked layout: Sketch3's lost linked projection warns; in
# Edit Sketch the palette's button acknowledges it, its right-click menu shows
# it again, Undo, Redo and Cancel Sketch take the sketch edit's way, the
# warnings badge and the Timeline follow, and the saved design keeps the
# acknowledgement.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-acknowledge-warning-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-acknowledge-warning.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-acknowledge-warning.mitcad-ui
ui_start_display

# acknowledge NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own, then the saved design
# opened again.
acknowledge() {
  local name=$1
  shift
  echo "=== Sketch Palette Acknowledge Warning, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/project-again-successor.json" --save "$files/warned.mitcad" \
    > "$files/cli.log" 2>&1 || { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/warned.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the acknowledge driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Acknowledged warning of Sketch3 from the Sketch Palette' "$name: Acknowledge Warning in the palette"
  ui_expect_log 'Showing warning again of Sketch3 from the Sketch Palette' "$name: Show Warning Again in the palette"
  ui_expect_log 'TestDriver: done' "$name: the palette, the badge and the Timeline follow one state"
  ui_expect_log 'Timeline cell Sketch3: warning, ' "$name: the warned cell is yellow"
  ui_expect_log 'Timeline cell Sketch3: ok, acknowledged' "$name: the acknowledged cell is not yellow"
  # The saved design, opened again: Sketch3's warning still acknowledged,
  # the same in the sketch query and the timeline.
  cat > "$files/check.json" << 'EOF'
[
  {"expect": {"query": {"query": "sketch", "uid": "F5"}, "result": {
    "warnings_acknowledged": true}}}
]
EOF
  "$cli" run "$files/check.json" --open "$files/warned.mitcad" > "$files/check.log" 2>&1 ||
    { cat "$files/check.log"; ui_fail "$name: the saved design lost the acknowledgement"; }
  echo "ok   $name: the saved design keeps the acknowledgement"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  acknowledge "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  acknowledge "Docked" --chrome=docked
fi
ui_finish 'UI Sketch Palette Acknowledge Warning'
