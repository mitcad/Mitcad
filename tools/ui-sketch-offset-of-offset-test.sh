#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchController.cpp app/commands/SketchCommands.cpp
# check-all sources: app/framework/CommandSession.cpp core/sketch core/geom2d/src/offset.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-of-offset.mitcad-ui tools/ui-scripts/sketch-offset-of-offset.json
# Offset of an ellipse's offset (mitcad#6368, GitHub mitcad/Mitcad#1895)
# through the real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-offset-of-offset.json: an ellipse and its offset
# 6 mm outside it): Offset on the offset's curve by 5 mm previews and is
# made without an error in the panel, and stays an offset of the first one
# when Edit Offset changes that one's distance. The steps are
# tools/ui-scripts/sketch-offset-of-offset.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-of-offset-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-offset-of-offset.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-offset-of-offset.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-offset-of-offset.json" --save "$work/offset-of-offset.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/offset-of-offset.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'offset of offset driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "an ellipse's offset is offset again and follows the first one"
ui_finish 'UI sketch Offset of an offset ellipse'
