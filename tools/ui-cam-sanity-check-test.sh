#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamSanity.cpp app/cam/CamSanityDialog.cpp app/cam/MainWindowCam.cpp
# check-all sources: app/browser/BrowserController.cpp core/model-cam/src/document/cam/sanity_check.rs
# check-all sources: core/model-cam/src/document/cam/sanity_compare.rs core/model-cam/src/document/cam/sanity_pictures.rs
# check-all sources: tools/ui-scripts/cam-sanity-check.mitcad-ui tools/ui-scripts/cam-setup-sheet-inch.json
# Sanity Check as the application runs it (mitcad#8011, docs/cam.md "Sanity
# Check"), in one start: the report from the setup's right-click, narrowed
# and saved as one file with its pictures in it; from the setup's panel
# after a post that was cancelled, with no saved file to compare; after a
# post, the saved file the same as the reviewed program; and, that file
# changed by another program, changed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-sanity-check-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-cam-sanity-check.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_CAM_LIBRARY_DIR=$work/cam-library
printf 'G20\nM2\n' > "$work/edited.ngc"

"$cli" run "$here/ui-scripts/cam-setup-sheet-inch.json" --save "$work/part.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-sanity-check.mitcad-ui
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/part.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' "the report, saved and made again after posting"

page=$work/report.html
[ -s "$page" ] || ui_fail "no saved report"
for text in 'Sanity Check</h1>' 'Look at this' 'src="data:image/svg+xml;base64,' \
  'All lengths in inches, feeds in in/min' '</html>'; do
  grep -qF -- "$text" "$page" || ui_fail "the saved report does not have: $text"
done
grep -qE 'src="[^d]|class="said"' "$page" && ui_fail "the saved report names another file or an unread sentence"
echo "ok   the saved report: one file with its pictures in it"
ui_finish "UI CAM Sanity Check: the report, its file, and the posted file against the reviewed program"
