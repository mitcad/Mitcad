#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/sketch app/commands/SketchCommands.cpp app/framework/TestDriver.cpp
# check-all sources: app/resources/layout/default.json core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-show-unconstrained-profile.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-show-unconstrained-profile.json
# Show Unconstrained Profile Curves (mitcad#3859), the input script
# tools/ui-scripts/sketch-show-unconstrained-profile.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/sketch-show-unconstrained-profile.json),
# in the Floating and the Docked layout: with a fully constrained rectangle
# and a free construction line the command, from the Sketch tab's
# Constraints menu and from the sketch's context menu, selects nothing and
# says that all profile curves are fully constrained while Show
# Unconstrained still selects the guide; a profile line whose length
# follows a free construction line is selected; a sketch of only a
# construction line and a point has no profile curves to check.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-show-unconstrained-profile-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-show-unconstrained-profile.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-show-unconstrained-profile.mitcad-ui
ui_start_display

# profile NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design.
profile() {
  local name=$1
  shift
  echo "=== Show Unconstrained Profile Curves, $name"
  "$cli" run "$here/ui-scripts/sketch-show-unconstrained-profile.json" --save "$work/profile-$name.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/profile-$name.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the profile curves driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Show Unconstrained Profile Curves says: All profile curves are fully constrained' \
    "$name: the profile curves of the rectangle confirmed beside a free guide"
  ui_expect_log 'Show Unconstrained: 1 curve(s), 2 point(s): c9, p10, p11' \
    "$name: Show Unconstrained still selects the free guide"
  ui_expect_log 'Show Unconstrained Profile Curves: 1 of 1 curve(s), solved: c1' \
    "$name: the profile line that moves with a free guide selected"
  ui_expect_log 'Show Unconstrained Profile Curves says: Nothing selected: the sketch has no profile curves' \
    "$name: a sketch without profile curves"
  ui_expect_log 'TestDriver: done' "$name: the Constraints menu and the context menu"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  profile "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  profile "Docked" --chrome=docked
fi
ui_finish 'UI sketch show unconstrained profile curves'
