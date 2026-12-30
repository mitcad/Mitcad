#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPresenter.hpp
# check-all sources: app/framework/ParameterField.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/commands app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/handle-field-focus-cases.json tools/ui-scripts/handle-field-focus-cases.mitcad-ui
# check-all sources: tools/ui-scripts/handle-field-focus-form.mitcad-ui tools/ui-scripts/handle-field-focus-small.mitcad-ui
# Numeric handles' keyboard handoff and value editor, the cases
# tools/ui-handle-field-focus-test.sh leaves (mitcad#3917, follow-up of
# mitcad#3828; GitHub mitcad/Mitcad#1322 and #1325), through the real UI with
# the in-process test driver, each script in the Floating layout (in the
# Docked one the first and the last, by
# tools/ui-handle-field-focus-cases-docked-test.sh twice a day,
# mitcad#6235):
#   - tools/ui-scripts/handle-field-focus-cases.mitcad-ui on the design
#     tools/ui-scripts/handle-field-focus-cases.json makes, with
#     MITCAD_TEST_INPUT_STATE giving Extrude a disabled Offset field and a
#     Distance 2 in a section folded at the start: Extrude's editor at zero
#     and at a negative distance, the drag from zero and below the start;
#     the editor's parameter list (an existing parameter) and Add User
#     Parameter (a new one), then Enter; the disabled field (no handoff, no
#     editor); the folded section opened by the drag; a modal dialog over
#     the drag (the dialog keeps the keyboard); Surface Extrude's two
#     Symmetric arrows (Distance) and its second arrow in Two Sides
#     (Distance 2); Revolve's Angle 2 ring; Free Move's X arrow; a Box
#     placement's Offset arrow while its field is folded under More (no
#     editor).
#   - tools/ui-scripts/handle-field-focus-form.mitcad-ui in an empty design,
#     in the Floating layout only (mitcad#5989): Edit Form's unitless Scale
#     Factor and Position, dragged and edited.
#   - tools/ui-scripts/handle-field-focus-small.mitcad-ui on the same design
#     in a 1100 x 760 window at Text size 150 %: the editor inside the 3D
#     View, clear of the panels and of the readouts (Extrude's arrow, a
#     Box's Height among its placement's readouts), and Hole's Depth
#     readout still opening it. Pocket Insert's Angle readout:
#     tools/ui-pocket-insert-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-handle-field-focus-cases-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The layout this run checks: Floating, the default one. The Docked passes
# are a test of their own, tools/ui-handle-field-focus-cases-docked-test.sh,
# which runs this script with docked, twice a day (mitcad#6235).
UI_LAYOUT_PASS=${UI_LAYOUT_PASS:-floating}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-handle-field-focus-cases.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The driver's own tick on the hidden display (mitcad#5989: 100 ms, then
# 30 ms): the five starts' some 1000 steps (a step a tick, a drag thirteen
# ticks, a typed text a tick a key) took most of the test's time waiting
# for the next tick. What a step waits for keeps its wait: an input step's
# settle after its last event (so the keyboard handoff after a drag still
# has it), wait-log and wait-idle for the state.
unset MITCAD_TEST_STEP_MS
export MITCAD_TEST_WORK=$work
# No multisampling (mitcad#6235, as ui-build's and ui-create's): the test
# reads logged places and states, never the view's pixels, and its frames,
# at four samples on the software renderer, took half of each drag's time or
# more. The samples are drawn by the UI tests that read pixels.
export MITCAD_VIEWPORT_AA=off
"$cli" run "$here/ui-scripts/handle-field-focus-cases.json" --save "$work/cases.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }

# run name script [options...]: one start of MitCad with that input script
# of tools/ui-scripts; the app ends with the script's last step.
run() {
  local name=$1 script=$2
  shift 2
  echo "=== $name"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the steps failed: $(grep -E 'TestDriver: FAIL' "$UI_LOG" | tail -3)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: every step"
}

ui_start_display
for layout in floating docked; do
  [ "$layout" = "$UI_LAYOUT_PASS" ] || continue
  export MITCAD_TEST_INPUT_STATE='solid.extrude:start_offset=disabled;solid.extrude:distance2=folded'
  run "handles and their fields ($layout)" handle-field-focus-cases.mitcad-ui \
    "--chrome=$layout" --open "$work/cases.mitcad"
  unset MITCAD_TEST_INPUT_STATE
done
# Edit Form's unitless handles in the Floating layout only (mitcad#5989):
# their drag and editor are the same in both; the editor's place clear of
# the Docked panels is the other scripts' in the Docked layout.
if [ "$UI_LAYOUT_PASS" = floating ]; then
  run "Edit Form's handles (floating)" handle-field-focus-form.mitcad-ui "--chrome=floating"
fi
# A larger Text size (Preferences › Display › Text size) for the starts
# that follow.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '\n[appearance]\ntextSize=150\n' >> "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
for layout in floating docked; do
  [ "$layout" = "$UI_LAYOUT_PASS" ] || continue
  run "a small window at Text size 150 % ($layout)" handle-field-focus-small.mitcad-ui \
    "--chrome=$layout" --open "$work/cases.mitcad"
done
ui_finish 'UI numeric handles and their fields: the remaining cases'
