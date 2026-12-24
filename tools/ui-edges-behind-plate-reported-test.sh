#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/BodyStencil.cpp app/view/BodyStencil.hpp app/PickContext.cpp
# check-all sources: app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/edges-behind-plate-reported.mitcad-ui
# Edges behind a thin plate in the reporter's design of MitCad Cloud report
# 2009 (mitcad#5393, the case of mitcad#5232 and mitcad#5209), when the
# private test files have it (MITCAD_MITCAD_REPORTED, cloud-2009/, never
# committed; the design found by its content id, the test skipped without
# the folder and failed when the folder does not hold it): a box of 4 mm
# wall plates with flat stiffeners welded on the outside of a side wall, in
# its home view's direction, centred on that wall and at the zoom of the
# reporter's screenshots (about 6.7 mm per device pixel). In Shaded with Visible Edges Only the wall's inner face is
# drawn where the stiffeners' edges lie behind it (none of them shows
# through), and a click there takes the wall's face, not a stiffener's edge.
# The input script tools/ui-scripts/edges-behind-plate-reported.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-edges-behind-plate-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2009"
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 52b18d22 ] && { design=$candidate; break; }
done < <(find "$reported" -maxdepth 1 -name '*.mitcad' 2> /dev/null | sort)
# The test files have the report's folder: a design not found there is a
# failure, not a skip, so the test cannot pass unseen when the filed
# design is renamed or replaced.
if [ -z "$design" ] && [ -n "$(find "$reported" -maxdepth 1 -type f -name '*.mitcad' 2> /dev/null)" ]; then
  ui_fail "the test files' folder of the report does not hold the design 52b18d22"
  exit 1
fi
if [ -z "$design" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2009)"
  echo "PASS: UI edges behind a thin plate in the reported design (skipped)"
  exit 0
fi

# One folder of its own under build/, written again by each run.
work=$root/build/ui-edges-behind-plate-reported
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
cp "$design" "$work/reported.mitcad"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/edges-behind-plate-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/reported.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the reported edges behind the plate driver timed out"; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver\|View body edges\|Selected: " "$UI_LOG" | tail -60 >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'View: opened at the design' "the design opened at its home view"
ui_expect_log 'View body edges against other bodies: at the faces' "the edges meet the other bodies' faces at their own depth"
ui_expect_log 'TestDriver: done' "no stiffener edge shows through the wall or is picked through it"
ui_finish "UI edges behind a thin plate in the reported design"
