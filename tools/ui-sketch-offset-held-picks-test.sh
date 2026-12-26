#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/EditTools.cpp app/sketch/OffsetPoints.cpp app/sketch/SketchController.cpp
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchModel.cpp app/sketch/OffsetPointPick.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-held-picks.mitcad-ui tools/ui-scripts/sketch-offset-held-picks.json
# check-all sources: tools/ui-scripts/sketch-offset-held-picks-reported.mitcad-ui
# Constraints and dimensions on a line's end that is held on an ellipse's
# derived offset (mitcad#6424, GitHub mitcad/Mitcad#1898): the input script
# tools/ui-scripts/sketch-offset-held-picks.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-offset-held-picks.json). The
# offset's computed point and the line's own one lie at one place: Symmetry,
# Horizontal/Vertical and Sketch Dimension take the line's, by clicks and
# from a selection made first; Coincident the one it needs; with the
# computed point alone the refusal stays.
# Then, when the private test files have it (MITCAD_MITCAD_REPORTED,
# github-1898/ or github-1896/; never committed), the reporter's design
# (tools/ui-scripts/sketch-offset-held-picks-reported.mitcad-ui), its archive
# and design found by their content ids: the three reported clicks add the
# Symmetry, which holds through a drag, undo, redo and the design opened
# again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-held-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-offset-held-picks.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}

# run_script script design: the input script on the design, to its end.
run_script() {
  export MITCAD_TEST_INPUT=$1
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$2"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch offset end picks driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

"$cli" run "$here/ui-scripts/sketch-offset-held-picks.json" --save "$work/offset-end-picks.mitcad" || exit 1
ui_start_display

echo "--- A line's end held on an ellipse's offset"
run_script "$here/ui-scripts/sketch-offset-held-picks.mitcad-ui" "$work/offset-end-picks.mitcad"
# The script waits for each step's log line and checks the model; the lines
# below name the steps.
ui_expect_log 'Status error: Symmetry not added: ' 'the computed point alone is refused and says why'
ui_expect_log ', p7' "Symmetry takes the line's own end where the offset has one too"
ui_expect_log 'Added constraint horizontal_points ' 'Horizontal/Vertical takes it too'
ui_expect_log ' = 24 mm' 'Sketch Dimension takes it by clicks'
ui_expect_log ' = 23 mm' 'and from the selection made first'
ui_expect_log ', c15' "Coincident with a line takes the line's own end"
ui_expect_log ', p12' "Coincident with a point holds it on the offset's end"
ui_expect_log 'TestDriver: done' 'the picks, the model checks, undo and redo ran'

# The reporter's design: in the report's archive (1abdf7eb), or filed
# unpacked (5e8d0c4b). The same archive came with GitHub mitcad/Mitcad#1896,
# whose folder may be the one that has it.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}"
mkdir -p "$work/unpacked"
for candidate in "$reported"/github-1898/*.zip "$reported"/github-1896/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 1abdf7eb ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 5e8d0c4b ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported/github-1898" "$reported/github-1896" -name '*.mitcad' 2> /dev/null | sort)
if [ -n "$design" ]; then
  echo "--- The reported design: its three clicks"
  cp "$design" "$MITCAD_TEST_WORK/offset-end-picks-reported.mitcad"
  run_script "$here/ui-scripts/sketch-offset-held-picks-reported.mitcad-ui" \
    "$MITCAD_TEST_WORK/offset-end-picks-reported.mitcad"
  ui_expect_log 'Coincident pick p140 refused: ' "a click on the line's end finds the offset's computed point"
  ui_expect_log ' on p289, p287, p298' "the reported clicks add the Symmetry on the line's own end"
  ui_expect_log 'TestDriver: done' 'it holds through a drag, undo, redo and the design opened again'
else
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED, github-1898 or github-1896)"
fi

ui_finish "UI constraints on a line's end held on an offset"
