#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/solver core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-point-alignment.mitcad-ui tools/ui-scripts/sketch-point-alignment.json
# check-all sources: tools/ui-scripts/sketch-point-alignment-verify.py
# Resting the pointer on a sketch point acquires it while the Sketch
# Palette's Snap to point alignment is on, and a drawing tool snaps level
# or plumb with it and to where two acquired points' guides cross
# (mitcad#4282, GitHub mitcad/Mitcad#1438), through the real UI on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-point-alignment.json): a
# circle's centre placed plumb with a line's end gets Vertical with it in
# the circle's undo step; a rectangle's corner where two points' guides
# cross gets Horizontal and Vertical; with the setting off nothing is
# acquired or added. The midpoint of a line is acquired as a point
# (mitcad#5755, GitHub mitcad/Mitcad#1808): a corner plumb with it and level
# with a point gets both constraints and follows the midpoint when the line
# moves; a point placed off the guides releases them too, Preferences ›
# Sketch › Snap to alignment guides off shows them without snapping, and
# Add constraints while drawing off snaps without a constraint. The tools'
# value fields stay off the acquired points' marks and the dashed guides
# (mitcad#7600, GitHub mitcad/Mitcad#2055).
# A line ended
# on a guide nearly level or plumb with its start gets its direction and the
# end's relation to the point, each once, and keeps both when dragged
# (mitcad#7599, GitHub mitcad/Mitcad#2053; the captured sketches checked by
# tools/ui-scripts/sketch-point-alignment-verify.py). The steps are
# tools/ui-scripts/sketch-point-alignment.mitcad-ui, run here in the
# Floating and the Docked layout (mitcad#5775), each from the default
# settings (the script leaves Point Alignment on); the same steps run on
# Windows and macOS.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-point-alignment-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-point-alignment.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-point-alignment.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-point-alignment.json" --save "$work/points.mitcad" || exit 1
ui_start_display
settings_root=$XDG_CONFIG_HOME
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms,
# as tools/ui-sketch-snap-hold-test.sh (mitcad#7831): the steps of mitcad#7599
# and mitcad#7600 took the script from 61 inputs to 172, whose settles came to
# 43 s, and the test from about 31 to 65 s. The script waits for what each
# step shows (a logged line, the undo depth, the fields' places); where nothing
# may happen it sleeps 1.2 s, three times the 0.4 s dwell, whatever the pace.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60

# point_alignment NAME CHROME: the script's steps in one layout, on a copy
# of the design in a folder of its own, with settings of the layout's own:
# Point Alignment off as by default (step 1 expects it so), whatever the
# other layout's run left.
point_alignment() {
  local name=$1 chrome=$2
  echo "=== Sketch point alignment, $name"
  local files=$work/$chrome
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export XDG_CONFIG_HOME=$settings_root/$chrome
  mkdir -p "$XDG_CONFIG_HOME/Mitcad"
  # Smooth view transitions off: a sketch's entry and Fit move the camera at
  # once, not in a glide of frames that the next input waits for.
  printf '\n[view]\nanimate=false\n' >> "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
  cp "$work/points.mitcad" "$files/points.mitcad" || { ui_fail "$name: the design could not be copied"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$files/points.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the sketch point alignment driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log ' p3 (alignment)' "$name: a circle centre plumb with a line end gets Vertical"
  ui_expect_log ' p4 (alignment)' "$name: a rectangle corner level with a point gets Horizontal"
  ui_expect_log ' c1:mid (alignment)' "$name: a rectangle corner plumb with a line midpoint gets Vertical"
  ui_expect_log 'Alignment guides shown without snapping: plumb with c1:mid' "$name: guides shown without snapping"
  ui_expect_log 'Sketch field length cues moved: ' "$name: the Length field off an acquired point's mark and guide"
  ui_expect_log 'TestDriver: done' "$name: points acquired, aligned to and turned off"
  python3 -I "$here/ui-scripts/sketch-point-alignment-verify.py" "$files" ||
    ui_fail "$name: the captured lines do not have the expected ends and constraints"
}

# Each layout in a run of its own (ui-sketch-point-alignment-docked).
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  point_alignment "$layout" "$layout"
done
ui_finish 'UI sketch point alignment'
