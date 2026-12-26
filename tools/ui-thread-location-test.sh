#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/framework/TestDriverViewShapes.cpp
# check-all sources: core/model/src/features/thread.rs geometry/src/thread.cpp tools/cli
# check-all sources: tools/ui-scripts/thread-location.mitcad-ui tools/ui-scripts/thread-location.json
# Thread Location on a thread over the whole face (mitcad#6672, GitHub
# mitcad/Mitcad#1796) through the real UI, the shared input script
# tools/ui-scripts/thread-location.mitcad-ui (also run by
# tools/ui-windows-thread-location-test.ps1 and
# tools/ui-macos-thread-location-test.sh) on a design that mitcad-cli makes
# (tools/ui-scripts/thread-location.json): on a shaft (cosmetic) and in a
# through bore (modeled) the choice shows with Full Length on, Low End puts
# a chamfer at the Start on the low end in the preview, after OK, and after
# the design is saved, opened and the thread edited; High End is stored as
# no location.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-location-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-thread-location.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/thread-location.mitcad-ui
"$cli" run "$here/ui-scripts/thread-location.json" --save "$work/thread-location.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/thread-location.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'thread location driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Thread panel: Low End kept over the whole face'
ui_finish 'UI Thread Location over the whole face'
