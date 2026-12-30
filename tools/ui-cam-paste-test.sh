#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/browser/BrowserController.cpp
# check-all sources: core/model/src/cam/copied.rs core/model-cam/src/document/cam/paste.rs core/model-api/src/cam.rs
# check-all sources: tools/ui-scripts/cam-paste.mitcad-ui tools/ui-scripts/cam-paste-job.json
# check-all sources: tools/ui-scripts/cam-paste-frame.json
# Copy and Paste of CAM operations that follow each other (mitcad#6618),
# the input script tools/ui-scripts/cam-paste.mitcad-ui on two designs: a
# setup with a rest machining, a V-Carve Clearance, a toolpath pattern and
# manual G-code pasted in its own design and into another one, and the rest
# machining alone into a setup that has an operation of the number it
# followed: the copies follow the copies made with them, else none, and the
# message names the one to choose an operation for.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-paste-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-cam-paste.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-paste.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$work/cam-library
"$cli" run "$here/ui-scripts/cam-paste-job.json" --save "$work/job.mitcad" > "$work/cli-job.log" 2>&1 ||
  { cat "$work/cli-job.log"; ui_fail "mitcad-cli: the design copied from"; exit 1; }
"$cli" run "$here/ui-scripts/cam-paste-frame.json" --save "$work/frame.mitcad" > "$work/cli-frame.log" 2>&1 ||
  { cat "$work/cli-frame.log"; ui_fail "mitcad-cli: the design pasted into"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/job.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the CAM paste driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'CAM pasted operation Rest (2) follows Rough (2)' "in the same design the copy follows the copy"
ui_expect_log 'CAM pasted operation Clear (2) follows Carve (2)' "a V-Carve Clearance's copy clears for the V-Carve's copy"
ui_expect_log 'CAM pasted operation Rest follows none' "alone in another design it follows none"
ui_expect_log 'Choose the operation to follow in: Rest.' "the message names the operation to choose one for"
ui_expect_log 'CAM pasted operation Clear follows Carve' "a setup pasted into another design keeps what follows what"
ui_expect_log 'TestDriver: quit' "every step ran"
ui_finish 'UI CAM paste: copies follow the copies made with them'
