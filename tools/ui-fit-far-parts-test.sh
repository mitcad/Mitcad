#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/FarGroups.hpp app/view/FarGroupsView.cpp app/view/BodyStencil.cpp
# check-all sources: core/model-base/src/far_groups.rs core/ffi/src/view_groups.rs core/import/src/iam_far.rs
# check-all sources: core/ffi-imports/src/iam_import.rs core/ipt/src/testassembly.rs app/files/FileDialogs.cpp
# check-all sources: tools/ui-scripts/fit-far-parts.mitcad-ui
# Fit of an assembly with a part 26 000 km from the rest (mitcad#7093): the
# input script tools/ui-scripts/fit-far-parts.mitcad-ui on the test
# project's far.iam (test_exchange --write-iam). The near parts are in the
# view after the open and after F6, one hides what is behind it, and the far
# part selected and fitted is drawn where it is.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fit-far-parts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
test_exchange=${UI_TEST_EXCHANGE:-$(cd "$(dirname "$UI_APP")/.." && pwd)/core/test_exchange}
# One folder of its own under build/, written again by each run.
work=$root/build/ui-fit-far-parts
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
"$test_exchange" --write-iam "$work/iam" > "$work/write.log" 2>&1 ||
  { cat "$work/write.log"; ui_fail "test_exchange: the test assemblies"; exit 1; }
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/fit-far-parts.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/iam/far.iam"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the far parts driver timed out"; exit 1; }
wait "$UI_RUNNER" || { grep -n "TestDriver\|View: \|Fit: " "$UI_LOG" | tail -40 >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the near parts framed and drawn right, the far part fitted when selected"
ui_finish "UI Fit with parts far away"
