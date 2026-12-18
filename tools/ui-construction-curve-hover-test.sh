#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/framework/Selection.cpp tools/cli
# check-all sources: app/commands/SweepCommands.cpp
# check-all sources: core/model/src/features/helix_curve.rs core/model/src/features/intersection_curve.rs
# check-all sources: tools/ui-scripts/construction-curve-hover.mitcad-ui
# check-all sources: tools/ui-scripts/construction-curve-hover.json
# check-all sources: app/framework/MenuKeepOpen.cpp
# Construction curves in the view with no command (mitcad#3075, GitHub
# mitcad/Mitcad#1081) through the real UI, the input script
# tools/ui-scripts/construction-curve-hover.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/construction-curve-hover.json): a
# Helix Curve and an Intersection Curve hover as their features under the
# pointer and stop when it leaves, a click selects them, also a Helix Curve
# of a component placed as an occurrence (mitcad#3147); Construction
# Geometry off in the Selection Filters, or the curve's light bulb off,
# and the helix does not hover; Pipe's Path takes the helix clicked in the
# view; Sweep's Path hovers the helix readably (at least 3:1 against its
# orange, mitcad#3180), stops when the pointer leaves and takes it on a
# click.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construction-curve-hover-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-construction-curve-hover.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/construction-curve-hover.mitcad-ui
"$cli" run "$here/ui-scripts/construction-curve-hover.json" --save "$work/curves.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/curves.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'construction curve hover driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Idle hover: feature F1' 'the helix curve hovers with no command'
ui_expect_log 'Idle hover: feature F4' 'the intersection curve hovers with no command'
ui_expect_log 'Idle hover: feature F5 in O1' "the placed component's helix curve hovers with no command"
ui_expect_log 'Selected: 1 feature [feature F5 in O1]' "a click selects the placed component's helix curve"
ui_expect_log 'Pipe Path: 1 feature [feature F1]' "Pipe's Path takes the helix clicked in the view"
ui_expect_log 'Command hover: feature F1 in Hover, darker' "Sweep's Path hovers the helix readably"
ui_expect_log 'Sweep Path: 1 feature [feature F1]' "Sweep's Path takes the helix clicked in the view"
ui_expect_log 'TestDriver: done' 'every step passed'
ui_finish 'UI construction curve hover'
