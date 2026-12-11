#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp
# check-all sources: core/model/src/document/body_paste.rs core/model-api/src/body_paste.rs tools/cli
# check-all sources: tools/ui-scripts/body-paste-reported.mitcad-ui tools/ui-scripts/body-paste-library.json
# Copy and Paste of bodies between designs (mitcad#4094) with the
# reporter's design of MitCad Cloud report 1541 as the destination, when
# the private test files have it (MITCAD_MITCAD_REPORTED, cloud-1541/, the
# reporter's archive; never committed; the archive and its design found by
# their content ids, the test skipped without the folder and failed when
# the folder has neither): a screw body and a nut's occurrence copied in a
# hardware library's window paste into a new component of the reporter's
# design in another window, Move/Copy places them, Undo takes the paste
# back in one step, and the library does not change. The same steps on
# small designs, in both layouts and on Windows:
# tools/ui-body-paste-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-body-paste-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-body-paste-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: in the reporter's archive (fd7416fc), or filed unpacked.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-1541"
mkdir -p "$work/unpacked"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = fd7416fc ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = c5ae922d ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
# The test files have the report's folder: a design not found there is a
# failure, not a skip, so the test cannot pass unseen when the filed
# archive is renamed or replaced.
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive fd7416fc nor the design c5ae922d"
fi
if [ -z "$design" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1541)"
  echo "PASS: Copy and Paste of bodies into the reported design (skipped)"
  exit 0
fi
cp "$design" "$work/reported.mitcad"
"$cli" run "$here/ui-scripts/body-paste-library.json" --save "$work/library.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/body-paste-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/library.mitcad"
for _ in $(seq 1 4500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the reported body paste driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Copied bodies for a paste: 2 (Screw, Nut)' 'the screw and the nut copied in the library'
ui_expect_log 'Placed 2 pasted bodies (Paste 2 Bodies)' "pasted into the reporter's design and placed"
ui_expect_log 'Undo: Paste 2 Bodies' 'Undo takes the paste back in one step'
ui_expect_log 'TestDriver: quit' 'every step ran'
ui_finish "UI Copy and Paste of bodies into the reporter's design"
