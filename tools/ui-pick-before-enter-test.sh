#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp app/framework/CommandSessionHover.cpp
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: tools/ui-scripts/pick-before-enter.mitcad-ui tools/ui-scripts/panel-message-top.json tools/cli
# Clicks and Enter take effect in the order they were made (mitcad#7012)
# through the real UI, the input script
# tools/ui-scripts/pick-before-enter.mitcad-ui on a cube that mitcad-cli
# makes (tools/ui-scripts/panel-message-top.json): edges clicked for Fillet
# while its earlier preview's display meshes are still refined, and Enter
# at once or just as that job ends. OK waits for the picks and for their
# preview, and the fillet has them all; Esc drops the clicks with the
# command. (Enter went ahead on the earlier preview, and the pick was lost.)
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-before-enter-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-pick-before-enter.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/pick-before-enter.mitcad-ui
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/pick-before-enter.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/pick-before-enter.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
ui_expect_log 'Fillet: OK waits for the picks made before it' 'Enter waits for the picks made before it'
ui_expect_log 'Added fillet on 3 edge' 'two edges clicked before Enter are in the fillet'
ui_expect_log 'Added fillet on 2 edge' 'an edge clicked before an Enter at the end of the job is in the fillet'
ui_expect_log 'Command Fillet cancelled' 'Esc drops the click with the command'
ui_expect_log 'TestDriver: done' 'clicks, Enter and Esc in their order'
ui_finish 'UI a pick made before Enter is in the feature'
