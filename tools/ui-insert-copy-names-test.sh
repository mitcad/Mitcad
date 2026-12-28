#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: core/model/src/document/components.rs core/model/src/document/copy.rs
# check-all sources: core/model/src/document/copy/kept.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/insert-copy-names.mitcad-ui tools/ui-scripts/insert-copy-names-source.json
# check-all sources: tools/ui-scripts/linked-subassembly-row-holder.json
# Insert Component with Copy keeps the names of the design's bodies
# (mitcad#6935) through the real UI, the input script
# tools/ui-scripts/insert-copy-names.mitcad-ui: the Browser shows the
# source's names under the new component, and one Undo takes all back.
# mitcad-cli writes the design to insert (case.mitcad) and an empty design
# beside it, which the app opens, into build/ui-insert-copy-names, whose
# files each run writes anew.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that the path can be typed.
# Usage: tools/ui-insert-copy-names-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-insert-copy-names
mkdir -p "$work"
trap ui_cleanup EXIT
ui_clear_design_locks "$work"
"$cli" run "$here/ui-scripts/insert-copy-names-source.json" --save "$work/case.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design to insert"; exit 1; }
"$cli" run "$here/ui-scripts/linked-subassembly-row-holder.json" --save "$work/holder.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the holder"; exit 1; }
sed "s|@SOURCE@|$work/case.mitcad|" "$here/ui-scripts/insert-copy-names.mitcad-ui" > "$work/insert-copy-names.mitcad-ui"
export MITCAD_TEST_INPUT=$work/insert-copy-names.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --open "$work/holder.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "insert copy names driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Insert Component: copy' 'Insert Component with Copy'
ui_expect_log 'TestDriver: done' "the copy's bodies have the source's names in the Browser; one Undo takes all back"
ui_finish 'UI Insert Component as a copy keeps the body names'
