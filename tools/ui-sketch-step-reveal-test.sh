#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchItemList.cpp app/sketch/SketchItemList.hpp app/sketch/SketchOverlay.cpp
# check-all sources: app/sketch/SketchOverlay.hpp app/sketch/HoverReveal.cpp app/sketch/HoverReveal.hpp
# check-all sources: app/sketch/SketchHoverReveal.cpp app/sketch/SketchController.cpp app/sketch/SketchController.hpp
# check-all sources: app/commands/SketchCommands.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-step-reveal.mitcad-ui tools/ui-scripts/sketch-step-reveal.json
# A hidden sketch constraint revealed and deleted from its work step
# (mitcad#3647, GitHub mitcad/Mitcad#1241) through the real UI, the input
# script tools/ui-scripts/sketch-step-reveal.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-step-reveal.json): with Show
# constraints off, the pointer over a step of one constraint, or over a
# constraint's row in a step's hover list, draws that constraint's symbol,
# which stays briefly so that the pointer can reach it, is picked, selected
# and deleted there, and stays drawn while selected; a step of several
# items reveals nothing as a whole; Delete on the step's or the row's menu
# deletes that constraint alone, with Show constraints off and on; undo
# brings it back without the reveal.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-step-reveal-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-step-reveal.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# Every constraint's symbol place logged (to hover and click k9's), and a
# linger of 5 s, so that the pointer reaches the symbol in time on a loaded
# machine.
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1
export MITCAD_TEST_REVEAL_LINGER_MS=5000
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-step-reveal.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-step-reveal.json" --save "$work/step-reveal.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/step-reveal.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch step reveal driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch step reveal: k9 (hover)' 'the Tangent step reveals its hidden symbol'
ui_expect_log 'Sketch step reveal: k9 (selection)' 'the selection keeps the revealed symbol'
ui_expect_log 'Sketch step item k8 menu: Delete' "a constraint's row offers Delete"
ui_expect_log 'Sketch step s3 menu: Delete' "a constraint's step offers Delete"
ui_expect_log 'TestDriver: done' 'reveal and delete a hidden constraint from its work step'
ui_finish 'UI sketch step reveal'
