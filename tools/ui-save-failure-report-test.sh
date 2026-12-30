#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/Dialogs.cpp app/report core/model/src/file core/model-leaves/src/file core/ffi/src/lib.rs
# check-all sources: tools/ui-scripts/save-failure-report.mitcad-ui tools/cli/tests/v1_boss.mitcad
# A save's failure in a feedback report (mitcad#4218) through the real UI,
# by the driver script tools/ui-scripts/save-failure-report.mitcad-ui:
#   1. Save As of an opened design over a folder of that name (Replace
#      answered Yes): the save fails, the message names the step that
#      failed and why, and the design's own file is left as it was. (Save
#      As's place dialog refuses a folder that does not exist by itself,
#      before the model writes anything.)
#   2. Send Feedback right after it: the preview's recent actions and the
#      report sent to the tracker carry the failure's text, so a report
#      sent after the (modal) error dialog has the error without a
#      screenshot.
# No browser opens: MITCAD_TEST_LOG_URLS=1 (ui-test-lib.sh) logs the
# prefilled issue form's address instead, and the test reads its body.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-save-failure-report-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-save-failure-report.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
TRACKER=https://tracker.test/mitcad/issues
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[reports]\nissueUrl=%s\n' "$TRACKER" > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"

# The design, and a folder where Save As writes its copy: the model cannot
# open it for writing (also as root).
cp "$root/tools/cli/tests/v1_boss.mitcad" "$work/design.mitcad" || ui_fail "the design's copy"
mkdir "$work/copy.mitcad" || ui_fail "the folder copy.mitcad"
before=$(cksum < "$work/design.mitcad")

# url_part url title|body: a query parameter, decoded.
url_part() {
  python3 -I -c 'import sys, urllib.parse as u; print(u.parse_qs(u.urlsplit(sys.argv[1]).query)[sys.argv[2]][0])' "$1" "$2"
}
# expect_in text needle description
expect_in() {
  grep -qF -- "$2" <<< "$1" || ui_fail "$3: '$2' missing"
  echo "ok   $3"
}

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/save-failure-report.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/design.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

[ -d "$work/copy.mitcad" ] && [ -z "$(ls -A "$work/copy.mitcad")" ] || ui_fail "the folder copy.mitcad was changed"
[ "$(cksum < "$work/design.mitcad")" = "$before" ] || ui_fail "the design's own file was changed"
echo "ok   the failed Save As left the design's file and the folder as they were"

URL=$(grep -o 'Open URL (test, not opened): .*' "$UI_LOG" | tail -1 | sed 's/^Open URL (test, not opened): //')
[ -n "$URL" ] || ui_fail "no issue form address logged"
expect_in "$URL" "$TRACKER/new?title=" "the tracker of the settings"
BODY=$(url_part "$URL" body)
expect_in "$BODY" "### Recent actions" "the recent actions in the report"
expect_in "$BODY" "command file.save_as" "the Save As in the recent actions"
expect_in "$BODY" "save failed: Could not save " "the save's failure in the recent actions"
expect_in "$BODY" "could not open it for writing: " "the failed step in the report"

ui_finish "UI save failure report test"
