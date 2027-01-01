#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/framework/CommandRegistry.cpp app/framework/CommandSession.cpp
# check-all sources: app/MainWindow.cpp app/browser/BrowserController.cpp core/model/src/features/combine.rs tools/cli
# check-all sources: tools/ui-scripts/combine-edit.mitcad-ui tools/ui-scripts/combine-edit.json
# A Boolean edited from the timeline (mitcad#8058, GitHub mitcad/Mitcad#2120)
# through the real UI: the steps tools/ui-scripts/combine-edit.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/combine-edit.json). A cut
# made in Combine opens again by Edit Feature and by a double-click with what
# was saved, a changed operation changes that step, and a tool beside the
# target stays in the target's occurrence.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-combine-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-combine-edit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/combine-edit.mitcad-ui
"$cli" run "$here/ui-scripts/combine-edit.json" --save "$work/combine-edit.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/combine-edit.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'combine edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'a Combine edited from the timeline'
ui_finish 'UI Combine edited from the timeline'
