#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPanel.hpp app/cam/MainWindowCam.cpp
# check-all sources: core/model/src/document/cam.rs core/model/src/document/cam
# check-all sources: tools/ui-scripts/cam-generate-failures-reported.mitcad-ui
# Failed CAM operations in the Browser and the message band on the reported
# design of GitHub mitcad/Mitcad#893 (mitcad#2891, after mitcad#2841;
# app/COMMANDS.md "Failed CAM operations in the Browser"), when the private
# test files have it (MITCAD_MITCAD_REPORTED, github-893/, the reporter's
# archive filed there by mitcad#3219; never committed; its archive and
# design found by their content ids, the test skipped without the folder
# and failed when the folder has neither): two mill setups, each with an
# operation on a tool the
# machine's library does not have. The input script
# tools/ui-scripts/cam-generate-failures-reported.mitcad-ui: Generate marks
# both operations in the error's color with the missing tool in their
# tooltips and the message band counts two; an edit or an undo of their
# inputs clears a failure; a setup row's Generate updates only its setup; a
# later successful Generate leaves no error; a setup without a machine is
# marked on its own row.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-generate-failures-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-generate-failures-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# The design: in the reporter's archive (4a22c8eb), or filed unpacked.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/github-893"
mkdir -p "$WORK/reported"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 4a22c8eb ]; then
    (cd "$WORK/reported" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 376d5430 ] && { design=$candidate; break; }
done < <(find "$WORK/reported" "$reported" -name '*.mitcad' 2> /dev/null | sort)
# The test files have the report's folder (its archive filed by
# mitcad#3219): a design not found there is a failure, not a skip, so the
# test cannot pass unseen when the filed archive is renamed into another
# folder or replaced.
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report holds neither the archive 4a22c8eb nor the design 376d5430"
fi
if [ -z "$design" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-893)"
  echo "PASS: failed CAM operations in the Browser on the reported design (skipped)"
  exit 0
fi
# A copy to open: the test files stay as they are.
cp "$design" "$WORK/cam-generate-failures.mitcad"

export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-generate-failures-reported.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$WORK/cam-generate-failures.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM generate failures driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "failed operations and a setup without a machine marked in the Browser, counted in the band"
ui_finish "UI CAM generate failures: the Browser's rows and the message band on the reported design"
