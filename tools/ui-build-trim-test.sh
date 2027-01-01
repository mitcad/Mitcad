#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildTrimExtendCommand.cpp app/commands/BuildCommands.cpp app/build/BuildModel.cpp
# check-all sources: app/build/BuildParts.cpp app/framework/CommandSession.cpp app/framework/Selection.cpp
# check-all sources: app/framework/TestDriver.cpp app/MainWindow.cpp
# check-all sources: core/model/src/features/end_trim.rs core/model/src/features/edge_frame.rs core/model-build
# check-all sources: core/model-api/src/build.rs core/model-api/src/build_trims.rs
# check-all sources: tools/cli tools/ui-scripts/build-trim.mitcad-ui tools/ui-scripts/build-trim.json
# Trim/Extend (mitcad#8196) through the real UI, the input script
# tools/ui-scripts/build-trim.mitcad-ui, on a frame of tubes drawn in sketches
# (mitcad-cli; no library): the face first, then two profiles, one of them
# slanted, the preview, a gap, and both cut in one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-trim-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-build-trim.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/build-trim.json" --save "$work/build-trim.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; ui_fail 'mitcad-cli: the design'; exit 1; }

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/build-trim.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/build-trim.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the trim driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Trim/Extend: 2 profile(s), gap 5 mm: ' 'two profiles cut to one side in one step'
ui_expect_log 'TestDriver: done' 'Trim/Extend by its panel'
ui_finish 'UI Trim/Extend of two profiles'
