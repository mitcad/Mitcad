#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamNest.cpp app/cam/MainWindowCamNestView.cpp app/MainWindowJoints.cpp app/MainWindowMotion.cpp app/MainWindowExplode.cpp app/cam/NestPartsDialog.cpp app/OcctViewer.cpp core/model-cam/src/document/cam/nest.rs core/model-api/src/cut_sheets/nest.rs core/model-drawing/src/nesting.rs app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/nest-parts.mitcad-ui tools/ui-scripts/nest-parts.json
# Nest Parts (mitcad#3698, follow-up of mitcad#3362) through the real UI:
# the shared input script tools/ui-scripts/nest-parts.mitcad-ui (also run
# by tools/ui-windows-nest-parts-test.ps1 and tools/ui-macos-nest-parts-test.sh)
# on a design that mitcad-cli makes (tools/ui-scripts/nest-parts.json). The
# Nest Parts dialog lays two boards out on a stock sheet, three copies with
# a setup for the sheet; the copies are drawn in the view, and a face
# clicked on a copy selects its board's own face, highlighted on the copies
# only while the board is hidden; a joint's animation and a motion study's
# playback keep the copies drawn on their sheets (mitcad#3758).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-nest-parts-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-nest-parts.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/nest-parts.mitcad-ui
design=$work/nest-parts.mitcad
"$cli" run "$here/ui-scripts/nest-parts.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'nest-parts driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Nest Parts: 3 of 3 copies on 1 sheet(s), 0 issue(s)' 'the parts were nested'
ui_expect_log 'Nest copies shown: Nest 1 S01 3' 'the copies were drawn'
ui_expect_log 'TestDriver: done' 'Nest Parts (mitcad#3698): every step of the script'
ui_finish 'UI nest-parts'
