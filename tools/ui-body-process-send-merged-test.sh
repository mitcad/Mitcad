#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowPrint.cpp app/files/Print3d.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/exchange core/model-leaves/src/exchange core/model/src/exchange.rs
# check-all sources: core/model-api/src/exchange.rs tools/cli
# Send to Slicer's Merge into One Part (mitcad#5564), the input script
# tools/ui-scripts/body-process-send-merged.mitcad-ui on two touching boxes
# and a cylinder apart (tools/ui-scripts/body-process-send-merged.json):
# the box shows with the three bodies, off at first and remembered once
# ticked; with STL Send writes one file of the three joined, with 3MF one
# object of one part, read back here
# (tools/ui-scripts/body-process-send-merged-verify.py), the design keeping
# its three bodies; the box is unavailable, its tooltip saying why, with
# bodies of different materials and with the design's plates sent.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-body-process-send-merged-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-body-process-send-merged.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/body-process-send-merged.mitcad-ui
# The app's temporary folder, where the files for the slicer go.
export TMPDIR=$WORK/tmp
mkdir -p "$TMPDIR" "$XDG_CONFIG_HOME/Mitcad"
"$CLI" run "$here/ui-scripts/body-process-send-merged.json" --save "$WORK/body-merge.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
# A slicer that does nothing, 3MF, the box off: the file stays where it
# was written.
printf '[print]\nslicerName=Fixture slicer\nslicerProgram=%s\nformat=3mf\nreuseWindow=false\nmergeOnePart=false\n' \
  "$(command -v true)" > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/body-merge.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Merge into One Part driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' \
  "the bodies sent as one part: one STL file, one 3MF object, unavailable with different materials or the plates"
python3 -I "$here/ui-scripts/body-process-send-merged-verify.py" "$TMPDIR/mitcad-print/body-merge/body-merge.3mf" ||
  ui_fail "the 3MF of the bodies as one part"
ui_finish "UI Send to Slicer's Merge into One Part"
