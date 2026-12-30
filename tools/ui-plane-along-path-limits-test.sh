#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp core/model/src/features/construction/plane.rs
# check-all sources: core/model/src/features/geom_ref.rs core/model/src/document/datums.rs tools/cli
# check-all sources: tools/ui-scripts/plane-along-path-limits.mitcad-ui tools/ui-scripts/plane-along-path-limits.json
# Plane Along Path's path limits (mitcad#3529, GitHub mitcad/Mitcad#1194)
# and its Distance handle (mitcad#3895, GitHub mitcad/Mitcad#1195) through
# the real UI: tools/ui-scripts/plane-along-path-limits.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/plane-along-path-limits.json):
# a saved plane along a chain of two top edges of a block, opened for edit,
# marks the chain's start "Distance 0" and its end "Distance 1"; its normal
# is the Distance arrow from where the plane stands, which takes the pointer
# and turns over with Reverse Normal while the plane and the marks stay;
# dragged towards its head, the plane moves along the chain and Distance
# follows; Physical Distance reads the same places "Length 0 mm" and
# "Length 100 mm" and the arrow drags the Length; a plane round a circle
# has one mark at its seam, "Distance 0 and 1", and its arrow.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-plane-along-path-limits-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-plane-along-path-limits.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
design=$work/plane-along-path-limits.mitcad
"$cli" run "$here/ui-scripts/plane-along-path-limits.json" --save "$design" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/plane-along-path-limits.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed or the application ended'; exit 1; }
UI_RUNNER=""
ui_expect_log 'Preview marker Plane Along Path Distance 0 world ' 'the chain'"'"'s start marked Distance 0'
ui_expect_log 'Preview marker Plane Along Path Distance 1 world ' 'the chain'"'"'s end marked Distance 1'
ui_expect_log 'Arrow direction Plane Along Path distance.0: 1.000,0.000,0.000' 'the Distance arrow along the normal'
ui_expect_log 'Handle pointed Plane Along Path distance' 'the Distance arrow takes the pointer'
ui_expect_log 'Arrow direction Plane Along Path distance.0: -1.000,0.000,0.000' \
  'Reverse Normal turned the Distance arrow over'
ui_expect_log 'Handle drag Plane Along Path distance: color ' 'the Distance arrow dragged'
ui_expect_log 'Arrow direction Plane Along Path length.0: -1.000,0.000,0.000' 'Physical Distance turned the arrow into the Length'"'"'s'
ui_expect_log 'Manipulator Plane Along Path length dragged to ' 'the arrow drags the Length'
ui_expect_log 'Preview marker Plane Along Path Length 100 mm world ' 'Physical Distance marks the whole length'
ui_expect_log 'Preview marker Plane Along Path Distance 0 and 1 world ' 'one mark at a closed path'"'"'s seam'
ui_expect_log 'TestDriver: done' 'Plane Along Path limits'
ui_finish 'UI Plane Along Path limits'
