#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildCommands.cpp app/build/BuildModel.cpp app/build/BuildParts.cpp app/build/BuildCatalog.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/OcctViewer.cpp
# check-all sources: core/model/src/build core/model-build core/model-api/src/build.rs
# check-all sources: tools/ui-scripts/build-frame-section.mitcad-ui tools/ui-scripts/build-frame-section.json
# check-all sources: tools/ui-build-line-frame-fixture.sh tools/ui-scripts/build-line-frame.json
# check-all sources: tools/ui-scripts/derived-part-edit-profile.json tools/ui-scripts/derived-part-edit-library.json
# Profile Frame on a Custom Sketch Profile frame (mitcad#6248, GitHub
# #1883) through the real UI, the input script
# tools/ui-scripts/build-frame-section.mitcad-ui, with Profile Frame's
# synthetic test library (tools/ui-build-line-frame-fixture.sh): another
# sketch region, a library component and back, each previewed and one undo
# step; no see-through preview body stays drawn after Change or Cancel, nor
# in a design started afterwards.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-frame-section-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-build-line-frame-fixture.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-frame-section.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
make_build_line_frame_fixture "$cli" "$here/ui-scripts" "$work" > "$work/setup.log" 2>&1 || {
  cat "$work/setup.log" >&2
  exit 1
}
"$cli" run "$here/ui-scripts/build-frame-section.json" --save "$work/build-frame-section.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail 'mitcad-cli: the design'; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/build-frame-section.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-frame-section.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'frame section driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'BUILD profile frame section: ' 'a sketch region picked as the frame section'
ui_expect_log 'Part picker chose test-profiles/p-rows-test' 'the frame swapped to a library component'
ui_expect_log 'TestDriver: done' 'the frame swapped each way, no preview left drawn'
ui_finish 'UI Profile Frame with a sketch section'
