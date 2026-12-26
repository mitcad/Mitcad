#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/MainWindowCamPlayer.cpp app/cam/CamPlayerDock.cpp
# check-all sources: core/cam/src/post core/model-cam/src/document/cam core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-post-gate.mitcad-ui tools/ui-scripts/cam-post-gate.json
# The post gate (hole-making plan H8; docs/cam.md "The post gate"), the
# input script tools/ui-scripts/cam-post-gate.mitcad-ui on a mill on
# LinuxCNC with a Facing that cuts 1.5 mm into the block
# (tools/ui-scripts/cam-post-gate.json): Post Process holds the program and
# lists the problem; Cancel and Show in Simulate write nothing; Write
# Anyway…, asked twice, writes the program with the problem at its start;
# without the problem it is written without asking, with no such lines;
# with a rack changer whose lines run into a keep-out zone it is held by
# the tool change's problem, which Simulate lists too (mitcad#6620); with
# the zone gone neither Simulate nor the status after the post says that all
# of the changer's moves are clear, as the first was not checked
# (mitcad#6865).
#
# Runs headless on Xvfb (see ui-test-lib.sh). UI_SHOTS=dir keeps the
# picture of the window that holds the program.
# Usage: tools/ui-cam-post-gate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-post-gate.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-post-gate.mitcad-ui
"$CLI" run "$here/ui-scripts/cam-post-gate.json" --save "$WORK/cam-post-gate.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
# A setup sheet of an earlier job beside the clean program: asked about,
# and kept (mitcad#6616).
echo 'an earlier job' > "$WORK/clean - setup sheet.html"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-post-gate.mitcad"
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
[ -z "${UI_SHOTS:-}" ] || cp "$WORK"/*.png "$UI_SHOTS"/
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM post gate driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "Post Process held, Cancel, Show in Simulate, Write Anyway, a clean post, a held tool change and one not checked whole"

ANYWAY=$WORK/anyway.ngc
CLEAN=$WORK/clean.ngc
RACK=$WORK/rack.ngc
[ -s "$ANYWAY" ] || ui_fail "no program written anyway"
[ -s "$CLEAN" ] || ui_fail "no clean program written"
[ -s "$RACK" ] || ui_fail "no program written with the rack changer free of contacts"
grep -qx '(WARNING: written although these safety checks failed.)' "$ANYWAY" ||
  ui_fail "the program written anyway does not list its problems"
grep -q '^(- Facing 1: the tool cuts into the part, 1.50 mm deep' "$ANYWAY" ||
  ui_fail "the program written anyway does not name the gouge"
grep -q 'safety checks failed' "$CLEAN" "$RACK" && ui_fail "a clean program lists problems"
[ "$(find "$WORK" -maxdepth 1 -name '*.ngc' | wc -l)" = 3 ] || ui_fail "not exactly the three programs written"
[ "$(cat "$WORK/clean - setup sheet.html")" = 'an earlier job' ] || ui_fail "the earlier setup sheet was replaced"
[ -s "$WORK/anyway - setup sheet.html" ] || ui_fail "no setup sheet written where there was none"
echo "ok   the programs: written anyway with the problem at the start; the clean ones without"
ui_finish "UI CAM post gate: held with the problem listed, Cancel, Show in Simulate, Write Anyway, a clean post, a rack changer's problem and its move not checked"
