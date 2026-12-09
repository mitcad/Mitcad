#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/browser/DocumentSnapshot.cpp app/resources/layout/default.json
# check-all sources: core/model/src/features/pocket_insert.rs core/model/src/document tools/cli
# check-all sources: tools/ui-scripts/pocket-insert.json tools/ui-scripts/pocket-insert.mitcad-ui
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# Pocket Insert through the Qt panel (mitcad#3672), using the same fixture
# and input script as the macOS and Windows runners. Its Angle readout's
# click opens the value editor (mitcad#3917: the numeric handles' editor of
# mitcad#3828 keeps the readouts' way in).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-pocket-insert.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/pocket-insert.json" --save "$work/pocket-insert.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/pocket-insert.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/pocket-insert.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Pocket Insert driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'three pockets cut and one edited'
ui_finish 'UI Pocket Insert'
