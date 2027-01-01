#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildFramePlateCommand.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandSession.cpp app/icons/build-frame-plate.svg tools/cli
# check-all sources: tools/ui-scripts/frame-plate-panel-looks.mitcad-ui tools/ui-scripts/build-frame-plate.json
# Frame Plate's panel in each of its four types (mitcad#7286) through the
# real UI, the input script
# tools/ui-scripts/frame-plate-panel-looks.mitcad-ui: the rows each type has
# and the others do not, with a plate of that type previewed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-frame-plate-panel-looks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-frame-plate-panel.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/frame-plate-panel-looks.mitcad-ui
ui_start_display

file=$work/frame.mitcad
"$cli" run "$here/ui-scripts/build-frame-plate.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo 'FAIL: mitcad-cli: the design'; exit 1; }
export MITCAD_TEST_WORK=$work
ui_start_app --ui=qt --no-mcp --no-recovery --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the panel's driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the panel in each type'
ui_finish "UI Frame Plate's panel"
