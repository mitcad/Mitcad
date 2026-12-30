#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model/src/document/threads.rs app/commands/HoleCommands.cpp core/model-api/src/threads.rs
# check-all sources: core/model/src/features/thread.rs core/model-leaves/src/features/thread_table.rs tools/cli
# check-all sources: tools/ui-scripts/thread-pipe-side.mitcad-ui tools/ui-scripts/thread-pipe-side.json
# The ISO taper pipe threads' side in the Thread panel (mitcad#6306) through
# the real UI, the input script tools/ui-scripts/thread-pipe-side.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/thread-pipe-side.json):
# on a hole's wall the designation starts at Rc and a new Size keeps it, on
# a shaft it is R, only the side's designations are offered, and a thread
# saved with the other side's keeps it listed in an edit. (A tapped Hole's:
# tools/ui-thread-size-test.sh.)
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-pipe-side-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-thread-pipe-side.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/thread-pipe-side.mitcad-ui
"$cli" run "$here/ui-scripts/thread-pipe-side.json" --save "$work/thread-pipe-side.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/thread-pipe-side.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'thread pipe side driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Thread panel: the taper pipe thread of the side the faces are on'
ui_finish 'UI Thread panel offers Rc in a hole and R on a shaft'
