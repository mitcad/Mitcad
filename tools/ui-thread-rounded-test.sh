#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/thread.rs geometry/src/thread.cpp tools/cli
# check-all sources: tools/ui-scripts/thread-rounded.mitcad-ui tools/ui-scripts/thread-rounded.json
# The Thread panel's Rounded Crests and Roots (mitcad#4186) through the
# real UI, the input script tools/ui-scripts/thread-rounded.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/thread-rounded.json): a
# rounded 1/4-20 BSW thread, edited, stays rounded through a class change;
# the box is hidden for a cosmetic thread and an ISO metric one; cleared,
# the thread has flat crests and roots.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-rounded-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-thread-rounded.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/thread-rounded.mitcad-ui
"$cli" run "$here/ui-scripts/thread-rounded.json" --save "$work/thread-rounded.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/thread-rounded.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'thread rounded driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Thread: a rounded Whitworth thread stays rounded on edit until the box is cleared'
ui_finish 'UI Thread Rounded Crests and Roots'
