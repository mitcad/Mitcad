#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/thread/undercut.rs core/model/src/features/thread.rs
# check-all sources: core/model/src/features/hole.rs geometry/src/thread.cpp tools/cli
# check-all sources: tools/ui-scripts/thread-undercut.mitcad-ui tools/ui-scripts/thread-undercut.json
# The Undercut controls of Thread and of Hole's tapped threads
# (mitcad#3137, mitcad#3309) through the real UI, the shared input script
# tools/ui-scripts/thread-undercut.mitcad-ui (also run by
# tools/ui-windows-thread-undercut-test.ps1 and
# tools/ui-macos-thread-undercut-test.sh) on a design that mitcad-cli
# makes (tools/ui-scripts/thread-undercut.json): an M6x1 thread ending at
# a shoulder gets a normal undercut and an M10x1.5 tapped hole a short
# recess; in each, a width typed in Custom stays when the size changes,
# and the edited feature keeps it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-undercut-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-thread-undercut.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/thread-undercut.mitcad-ui
"$cli" run "$here/ui-scripts/thread-undercut.json" --save "$work/thread-undercut.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/thread-undercut.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'thread undercut driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Thread and Hole: a typed undercut width stays when the size changes'
ui_finish 'UI Thread and Hole undercut controls'
