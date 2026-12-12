#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/framework/TestDriverFiles.cpp tools/cli
# check-all sources: tools/ui-scripts/feedback-paste.mitcad-ui tools/ui-scripts/feedback-region.json
# Send Feedback: a picture pasted from the clipboard as the report's
# screenshot (mitcad#4354), the shared input script
# tools/ui-scripts/feedback-paste.mitcad-ui (also run by
# tools/ui-windows-feedback-paste-test.ps1): with text on the clipboard
# Paste Image is disabled and the Paste key in the summary pastes the text;
# a picture put on the clipboard is pasted with the key and with the
# button, shown at its size, cropped, and in the report's preview at the
# cropped size; Whole Picture undoes the crop, and a lowered issue limit is
# said in the preview.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-feedback-paste-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-feedback-paste.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/feedback-paste.mitcad-ui
printf 'Pasted words' > "$WORK/clip.txt"
"$CLI" run "$here/ui-scripts/feedback-region.json" --save "$WORK/paste.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/paste.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'feedback paste driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Feedback: Paste Image disabled: no picture on the clipboard' 'Paste Image disabled without a picture'
ui_expect_log 'Feedback: picture pasted from the clipboard (320x200, the key)' 'the Paste key takes the picture'
ui_expect_log 'Feedback: picture pasted from the clipboard (400x250, the button)' 'Paste Image takes the picture'
ui_expect_log 'Report screenshot cropped to ' 'the pasted picture cropped'
ui_expect_log ', screenshot 400x250, design off' 'the whole pasted picture in the report'
ui_expect_log 'Report screenshot over the limit: ' 'a screenshot over the limit said in the preview'
ui_expect_log 'TestDriver: done' 'Send Feedback with a pasted picture'
ui_finish 'UI feedback paste'
