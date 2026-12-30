#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/HoleCommands.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/thread.rs core/model-leaves/data/threads.json tools/cli
# check-all sources: tools/ui-scripts/thread-size.mitcad-ui tools/ui-scripts/thread-size.json
# The Thread panel's size from a picked face (mitcad#1781) through the
# real UI, the shared input script tools/ui-scripts/thread-size.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/thread-size.json): an
# edited M60x3 thread keeps its size when its face is picked again, a size
# chosen by hand stays when a Ø65 shaft is picked (the fit warning shows; with
# nothing chosen it suggests M64x6, and Size 65 offers M65x2, mitcad#7866), and
# a Ø60 shaft with nothing chosen suggests M60x5.5 6g and is offered no
# internal pipe thread Rp, which a tapped Hole is (mitcad#6297). In both, a
# pipe Thread Type starts at Size 1/4 (mitcad#6304), and a tapped Hole's taper
# pipe thread is Rc, not the outside R (mitcad#6306).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thread-size-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-thread-size.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/thread-size.mitcad-ui
"$cli" run "$here/ui-scripts/thread-size.json" --save "$work/thread-size.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/thread-size.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'thread size driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Thread panel: a chosen or edited size stays, the nearest size suggested'
ui_finish 'UI Thread panel suggests the size only while none is chosen'
