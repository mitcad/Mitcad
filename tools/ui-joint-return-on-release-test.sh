#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/OcctViewer.cpp app/commands/JointCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp app/framework/TestDriverPointer.cpp
# check-all sources: core/model/src/document/joints.rs core/model/src/joints.rs core/model/src/features/joint.rs
# check-all sources: core/model-api/src/joints.rs core/solver tools/cli
# check-all sources: tools/ui-scripts/joint-return-on-release.mitcad-ui tools/ui-scripts/joint-return-on-release.json
# The Joint panel's Return on Release (mitcad#2853, mitcad#2812, GitHub
# mitcad/Mitcad#828) through the real UI, the input script
# tools/ui-scripts/joint-return-on-release.mitcad-ui, on a plunger on a
# slider that mitcad-cli makes (tools/ui-scripts/joint-return-on-release.json):
# without the option a drag leaves the plunger where it is dropped; with it
# set in the panel a drag and release puts the plunger back at its rest
# value with one undo step (and none when nothing changes), a cancelled drag
# leaves everything as it was, and cleared again a drag holds once more.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-return-on-release-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-joint-return-on-release.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-return-on-release.mitcad-ui
"$cli" run "$here/ui-scripts/joint-return-on-release.json" --save "$work/joint-return-on-release.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/joint-return-on-release.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'return on release driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log ': Joint1 tz 0 mm' 'a drag with Return on Release ends at the rest value'
ui_expect_log 'Drag of Plunger:1 cancelled' 'the cancelled drag ended without a release'
ui_expect_log 'Edited F3' 'Return on Release set and cleared in the Joint panel'
ui_expect_log 'TestDriver: done' 'Return on Release through the Joint panel and drags'
ui_finish 'UI a joint motion that returns to its rest value on release'
