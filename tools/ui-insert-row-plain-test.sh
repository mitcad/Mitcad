#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/files/MainWindowLinks.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/DocumentSnapshot.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/model-api/src/components.rs core/model/src/document/component_options.rs
# check-all sources: core/model/src/document/link_updates.rs tools/cli
# check-all sources: tools/ui-scripts/insert-row-plain.mitcad-ui tools/ui-scripts/insert-row-plain-source.json
# check-all sources: tools/ui-scripts/linked-subassembly-row-holder.json
# A design without components linked in a configuration row (mitcad#4254)
# through the real UI, the input script
# tools/ui-scripts/insert-row-plain.mitcad-ui. mitcad-cli writes the design
# to link (bar.mitcad: its bar in the root, with the presets Short and Long)
# and an empty design beside it, which the app opens. Insert Component >
# Linked > Whole design in the preset Long links the design with options in
# that row (the `components` query's link_options.row); the design changed
# in its tab and saved, Update Link reads it in Long again.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that the path can be typed.
# Usage: tools/ui-insert-row-plain-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-insert-row-plain.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/insert-row-plain-source.json" --save "$work/bar.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design to link"; exit 1; }
"$cli" run "$here/ui-scripts/linked-subassembly-row-holder.json" --save "$work/holder.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the holder"; exit 1; }
# The script with the linked design's path.
sed "s|@SOURCE@|$work/bar.mitcad|" "$here/ui-scripts/insert-row-plain.mitcad-ui" > "$work/insert-row-plain.mitcad-ui"
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$work/insert-row-plain.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --open "$work/holder.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "insert row plain driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Insert Component row: Long' 'Linked > Whole design in the preset Long chosen'
ui_expect_log 'Browser linked row Root/bar:1: Long' 'the Browser shows the row'
ui_expect_log 'TestDriver: done' 'a design without components linked in a row, Update Link of the changed file'
ui_finish 'UI design without components linked in a configuration row'
