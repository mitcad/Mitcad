#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/framework/Selection.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/browser
# check-all sources: app/MainWindow.cpp app/framework/TestDriver.cpp core/model/src/features/edge_frame.rs
# check-all sources: core/model/src/build core/model-build core/model-api/src/build.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/build-joints.mitcad-ui tools/ui-scripts/build-joints.json
# check-all sources: tools/ui-build-joints-fixture.sh
# check-all sources: tools/ui-scripts/build-end-meets-profile.json tools/ui-scripts/build-end-meets-library.json
# Joint conditions of profiles along sketch lines (mitcad#2200) through the
# real UI, the shared input script tools/ui-scripts/build-joints.mitcad-ui,
# with a library of one synthetic BUILD profile made here (mitcad-cli; no
# supplier's files), fetched from a local git repository, and a design of a
# sketch of a rectangle and a line across it: Profile along sketch lines with
# Corners Butt, an L swapped in Ends, a T set to Far Side with Shift + click.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-joints-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-build-joints-fixture.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-joints.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
make_build_joints_fixture "$cli" "$here/ui-scripts" "$work" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  ui_fail 'the library and the design'
  exit 1
}

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-joints.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-joints.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'joint conditions driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'BUILD profile along sketch lines: ' 'the sketch picked from the Browser'
ui_expect_log 'profile(s) along sketch lines' 'Place made the profiles along the lines'
ui_expect_log 'joint butt with ' 'Ends swapped the L that runs through'
ui_expect_log 'joint far_side with ' 'Shift + click set the T to Far Side'
ui_expect_log 'TestDriver: done' 'joints placed butted, swapped and set to Far Side'
ui_finish 'UI joint conditions along sketch lines'
