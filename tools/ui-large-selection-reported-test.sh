#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/browser
# check-all sources: app/framework/Selection.cpp app/framework/Selection.hpp
# check-all sources: core/model/src/features/combine.rs geometry/src/union_groups.cpp
# check-all sources: tools/ui-large-selection-lib.sh
# All of a large design selected and cleared (mitcad#1631, GitHub #235) on a
# design of the private test files (MITCAD_UI_LARGE_DESIGN, else the
# reported design of GitHub #133 under MITCAD_MITCAD_REPORTED; never
# committed; skipped without one): a window over all of it selects its
# edges, drawn through the bodies with nothing meshed, and Esc clears them,
# both timed. Nearly all of the test is the design's opening, the union of
# its 257 bodies, whose time is printed; so it is a test of its own
# (mitcad#6061), and tools/ui-large-selection-test.sh does the same on a
# made design of 256 bodies.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-large-selection-reported-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
source "$(dirname "$0")/ui-large-selection-lib.sh"
trap 'ui_cleanup' EXIT

LARGE=${MITCAD_UI_LARGE_DESIGN:-}
if [ -z "$LARGE" ] && [ -n "${MITCAD_MITCAD_REPORTED:-}" ]; then
  LARGE=$(find "$MITCAD_MITCAD_REPORTED" -maxdepth 1 -name 'github-133-*.mitcad' 2> /dev/null | sort | head -1)
fi
if [ -z "$LARGE" ] || [ ! -f "$LARGE" ]; then
  echo "skip the large design of the private test files (MITCAD_UI_LARGE_DESIGN or MITCAD_MITCAD_REPORTED)"
  echo "PASS: UI large selection on the reported design (skipped)"
  exit 0
fi

ui_start_display
UI_WINDOW_WAIT=180 ui_start_app --open "$LARGE"
for _ in $(seq 1 900); do
  grep -qF -- "Opened $LARGE" "$UI_LOG" && break
  sleep 0.2
done
ui_expect_log "Opened $LARGE" "the large design opened"
# Where the opening's time went, for the check's log (mitcad#6061).
grep -E "^(Computing .* done in [0-9]+ ms|Open .*: [0-9]+ ms: read )" "$UI_LOG" | cut -c1-300 | sed 's/^/     /'
ui_step "fit (F6)"                       ui_key F6
ui_wait_idle
ui_sync
select_all_and_clear "all of the large design"
ui_stop_app

ui_finish "UI large selection on the reported design"
