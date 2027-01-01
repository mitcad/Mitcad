#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/browser
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: core/model/src/build core/model/src/document/groups.rs core/model-build core/model-api/src/build.rs
# check-all sources: tools/ui-scripts/build-line-frame.mitcad-ui tools/ui-scripts/build-line-frame.json
# check-all sources: tools/ui-build-line-frame-fixture.sh
# check-all sources: tools/ui-scripts/derived-part-edit-profile.json tools/ui-scripts/derived-part-edit-library.json
# Profile Frame (mitcad#5579) through the real UI, the input script
# tools/ui-scripts/build-line-frame.mitcad-ui, with a library of one
# synthetic BUILD profile of two rows made here (mitcad-cli; no supplier's
# files), fetched from a local git repository, and a design of four
# profiles along the lines of a rectangle placed as one frame. Edit Frame
# leaves its default row unchanged, then Size Large and Change swap the
# profiles in one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-line-frame-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-build-line-frame-fixture.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-line-frame.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
make_build_line_frame_fixture "$cli" "$here/ui-scripts" "$work" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  exit 1
}

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-line-frame.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-line-frame.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'profile frame driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Timeline group Frame 1 folded at first' 'the frame one folded timeline group'
ui_expect_log 'Edit Frame of group Frame 1' 'Edit Frame opened Profile Frame'
ui_expect_log 'profile(s) become ' 'Change swapped every profile of the frame'
ui_expect_log 'TestDriver: done' 'the frame swapped in one undo step'
ui_finish 'UI profile frame'
