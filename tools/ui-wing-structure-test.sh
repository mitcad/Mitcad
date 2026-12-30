#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WingStructureCommand.cpp app/commands/WingStructureInputs.cpp app/commands/WingStructureDefinition.cpp
# check-all sources: app/framework/EditedRows.cpp core/model/src/features/wing_structure.rs core/model-api/src/wing_structures.rs
# check-all sources: tools/ui-scripts/wing-structure.mitcad-ui tools/ui-scripts/wing-structure-edit.mitcad-ui
# A wing's ribs and spars (mitcad#7196), in two starts: eleven ribs and two
# spars in a wing of two panels, built in the Floating layout with the root
# rib's own thickness, the check's findings and every view (Cancel first; the
# volumes by the reference), and a stored one edited in the Docked layout (a
# single rib that is gone, Cancel, OK, Undo, another wing picked). The camera
# rests through the previews. The shared steps are
# tools/ui-scripts/wing-structure.mitcad-ui and wing-structure-edit.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wing-structure-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-wing-structure.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_STEP_TIMES=1
ui_start_display

# structure NAME SCRIPT MESSAGE [app arguments]: a script's steps in one layout.
structure() {
  local name=$1 script=$2 message=$3
  shift 3
  echo "=== Wing structure, $name"
  export MITCAD_TEST_WORK=$work/$name MITCAD_TEST_INPUT=$here/ui-scripts/$script
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp --no-recovery "$@"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the wing driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Wing|wing' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: $message"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  structure "Floating" wing-structure.mitcad-ui \
    "eleven ribs and two spars built in the panel, with their check and views" --chrome=floating
  # The dots of the view at the picture of the marks: each more than its own
  # width of 26 pixels from every other, and all four there.
  awk '
  /^Manipulator Wing Structure [a-z]+[.][0-9]+ .* at -?[0-9]+,-?[0-9]+$/ { place[$4] = $NF }
  /^TestDriver: line [0-9]+: screenshot .*wing-structure-marks/ {
    seen = 1
    for (one in place) {
      ++count
      split(place[one], a, ",")
      for (other in place) {
        split(place[other], b, ",")
        far = sqrt((a[1] - b[1]) ^ 2 + (a[2] - b[2]) ^ 2)
        if (one < other && far <= 26) {
          printf "the dots %s and %s are %.0f pixels apart\n", one, other, far
          bad = 1
        }
      }
    }
    if (count != 4) { printf "%d dots at the picture of the marks, 4 expected\n", count; bad = 1 }
  }
  END { exit !(seen && !bad) }
' "$UI_LOG" >&2 || { ui_fail "Floating: the dots in the view lie on each other"; exit 1; }
fi
if ui_layout_part docked; then
  structure "Docked" wing-structure-edit.mitcad-ui \
    "a stored structure edited, its lost single rib resolved, canceled and kept" --chrome=docked

  # How long the preview of 101 ribs took, a report without a limit: by the
  # driver's times before the steps from the first wait after the typed spacing
  # on (it looks every few hundredths of a second).
  line=$(grep -nF "wait-log '^Wing Structure check: 101 ribs" "$here/ui-scripts/wing-structure-edit.mitcad-ui" | cut -d: -f1)
  awk -v check="$line" '
  /^TestDriver: time [0-9.]+ s$/ { time = $3; next }
  /^TestDriver: line [0-9]+: / {
    at = $3 + 0
    if (at == check - 1) typed = time
    if (at == check) preview = time
    if (at == check + 1) checked = time
  }
  END {
    if (typed == "" || preview == "" || checked == "") { print "Times: the preview of 101 ribs was not timed"; exit }
    printf "Times: 101 ribs previewed %.2f s after the typed spacing, checked after %.2f s\n",
      preview - typed, checked - typed
  }
' "$UI_LOG"
fi
ui_finish 'UI wing structure'
