#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/library/EditOptionsPanel.cpp
# check-all sources: app/commands/EditOptionsCommand.cpp app/MainWindowComponentOptions.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/MainWindowContextMenu.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model/src/document/link_tree.rs core/model/src/document/component_options.rs
# check-all sources: tools/ui-scripts/linked-subassembly-row.mitcad-ui
# check-all sources: tools/ui-scripts/linked-subassembly-row-source.json
# check-all sources: tools/ui-scripts/linked-subassembly-row-holder.json
# A design linked with its components in a configuration row (mitcad#2695)
# through the real UI, the shared input script
# tools/ui-scripts/linked-subassembly-row.mitcad-ui (also run by
# tools/ui-windows-linked-subassembly-row-test.ps1 and
# tools/ui-macos-linked-subassembly-row-test.sh). mitcad-cli writes the
# design to link (frame.mitcad: Rail:1, Length long, with the rows Short
# and Long) and an empty design beside it, which the app opens. Insert
# Component > Linked > Whole design in the row Long links the design with
# its components in that row (the `components` query's
# link_options.config); Edit Options... from the linked component's
# Browser row changes it to the row Short in one undo step, and Undo takes
# it back.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that the path can be typed.
# Usage: tools/ui-linked-subassembly-row-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-linked-subassembly-row.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/linked-subassembly-row-source.json" --save "$work/frame.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design to link"; exit 1; }
"$cli" run "$here/ui-scripts/linked-subassembly-row-holder.json" --save "$work/holder.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the holder"; exit 1; }
# The script with the linked design's path.
sed "s|@SOURCE@|$work/frame.mitcad|" "$here/ui-scripts/linked-subassembly-row.mitcad-ui" \
  > "$work/linked-subassembly-row.mitcad-ui"
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$work/linked-subassembly-row.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/holder.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "linked subassembly row driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Insert Component row: Long' 'Linked > Whole design in the row Long chosen'
ui_expect_log 'Edit Options of frame: row Short' 'Edit Options... changed the row to Short'
ui_expect_log 'TestDriver: done' 'a design linked with its components in a configuration row'
ui_finish 'UI linked subassembly in a configuration row'
