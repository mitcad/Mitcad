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
# the in-process test driver, each script in the Floating and the Docked
# layout:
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
#   - tools/ui-scripts/handle-field-focus-form.mitcad-ui in an empty design:
#     Edit Form's unitless Scale Factor and Position, dragged and edited.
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
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-handle-field-focus-cases.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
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
  export MITCAD_TEST_INPUT_STATE='solid.extrude:start_offset=disabled;solid.extrude:distance2=folded'
  run "handles and their fields ($layout)" handle-field-focus-cases.mitcad-ui \
    "--chrome=$layout" --open "$work/cases.mitcad"
  unset MITCAD_TEST_INPUT_STATE
  run "Edit Form's handles ($layout)" handle-field-focus-form.mitcad-ui "--chrome=$layout"
done
# A larger Text size (Preferences › Display › Text size) for the starts
# that follow.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '\n[appearance]\ntextSize=150\n' >> "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
for layout in floating docked; do
  run "a small window at Text size 150 % ($layout)" handle-field-focus-small.mitcad-ui \
    "--chrome=$layout" --open "$work/cases.mitcad"
done
ui_finish 'UI numeric handles and their fields: the remaining cases'
