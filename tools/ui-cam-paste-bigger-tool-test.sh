#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamToolFit.cpp app/browser/BrowserController.cpp
# check-all sources: tools/ui-scripts/cam-paste-bigger-tool.mitcad-ui
# check-all sources: tools/ui-scripts/cam-paste-bigger-tool-job.json tools/ui-scripts/cam-paste-bigger-tool-frame.json
# A Rest Machining's Bigger Tool pasted into another design (mitcad#6637),
# the input script tools/ui-scripts/cam-paste-bigger-tool.mitcad-ui on two
# designs whose machines have different cutters as tool 1: with Paste
# Operations and with Paste Setup the copy's Bigger Tool is the cutter it
# was in its own design, found on the other machine or added to it; one
# that its own machine has not got is left out, and the message names the
# operation.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-paste-bigger-tool-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-cam-paste-bigger-tool.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-paste-bigger-tool.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$work/cam-library
"$cli" run "$here/ui-scripts/cam-paste-bigger-tool-job.json" --save "$work/job.mitcad" > "$work/cli-job.log" 2>&1 ||
  { cat "$work/cli-job.log"; ui_fail "mitcad-cli: the design copied from"; exit 1; }
"$cli" run "$here/ui-scripts/cam-paste-bigger-tool-frame.json" --save "$work/frame.mitcad" > "$work/cli-frame.log" 2>&1 ||
  { cat "$work/cli-frame.log"; ui_fail "mitcad-cli: the design pasted into"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/job.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the CAM paste bigger tool driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' "the copies' Bigger Tool is the cutter copied, else none and said"
ui_finish "UI CAM paste bigger tool: a pasted Rest Machining keeps its Bigger Tool's cutter"
