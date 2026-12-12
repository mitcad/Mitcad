#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileDialogs.cpp app/files/MainWindowFiles.cpp app/framework/BusyMark.cpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/TestDriverModel.cpp
# check-all sources: core/model/src/document/link_parts.rs core/model/src/document/components.rs
# check-all sources: core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/link-part-rows.mitcad-ui tools/ui-scripts/link-part-rows-source.json
# check-all sources: tools/ui-scripts/link-parts-holder.json
# Choose Parts of a design with presets stays usable while the rows are read
# (mitcad#4336, GitHub mitcad/Mitcad#1501) through the real UI, the input
# script tools/ui-scripts/link-part-rows.mitcad-ui. mitcad-cli writes the
# design to choose parts of (Post, Bracket placed three times and Board,
# with the presets Short and Tall) and an empty design beside it, which the
# app opens. Insert Component > Linked > Choose parts... reads the rows on
# the model's worker: with that read held, three parts are ticked one after
# another and each tick is taken at once; let go, the presets offered are
# those for the ticks as they are, and OK links the chosen brackets. The
# hang marker is on (MITCAD_HANG_WATCHDOG_MS) and must write nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that the path can be typed.
# Usage: tools/ui-link-part-rows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-link-part-rows.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/link-part-rows-source.json" --save "$work/link-part-rows-source.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design to choose parts of"; exit 1; }
"$cli" run "$here/ui-scripts/link-parts-holder.json" --save "$work/holder.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the holder"; exit 1; }
# The script with the design's path.
sed "s|@SOURCE@|$work/link-part-rows-source.mitcad|" "$here/ui-scripts/link-part-rows.mitcad-ui" > "$work/link-part-rows.mitcad-ui"
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$work/link-part-rows.mitcad-ui
export MITCAD_TEST_WORK=$work
# The hang marker on, with room for a slow software renderer's steps.
export MITCAD_HANG_WATCHDOG_MS=10000
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/holder.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "link part rows driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Choose Parts: reading the rows of link-part-rows-source.mitcad' 'the rows read off the UI thread'
ui_expect_log 'Choose Parts: ticked Bracket:2' 'three parts ticked while the read was held'
ui_expect_log 'Choose Parts rows: Short, Tall (Short chosen)' 'the presets for the ticks as they are'
ui_expect_log 'Linked parts of link-part-rows-source: Bracket:1, Bracket:2' 'OK links the two brackets'
ui_expect_log 'TestDriver: done' 'choosing parts of a design with presets'
# The marker's own line (HangWatchdog: "UI not responding for N s"), not the
# driver's echo of the script's expect-never line.
hang=$(grep -v '^TestDriver:' "$UI_LOG" | grep -m1 'UI not responding for [0-9]' || true)
if [ -n "$hang" ]; then
  ui_fail "the hang marker wrote: $hang"
  exit 1
fi
echo "ok   no hang line in the log"
ui_finish 'UI chosen parts of a design with presets'
