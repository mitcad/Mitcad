#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/commands/SurfaceCommands.cpp app/framework/Command.cpp
# check-all sources: app/framework/Selection.cpp app/framework/OpeningEdges.cpp app/OcctViewer.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp core/model/src/features/path.rs
# check-all sources: core/model/src/features/pipe.rs core/model/src/features/sheet_edges.rs tools/cli
# check-all sources: tools/ui-scripts/pipe-open-edge.mitcad-ui tools/ui-scripts/pipe-open-edge.json
# Pipe's Path, Sweep's Path and Loft's Centerline take a surface body's open
# edges (mitcad#8171) through the real UI, the shared input script
# tools/ui-scripts/pipe-open-edge.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/pipe-open-edge.json: three boxes without their top
# faces): a single edge as each one's path, a pipe's whole rim with Chain
# Selection, and the pipe edited with its edge still picked.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pipe-open-edge-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-pipe-open-edge.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/pipe-open-edge.mitcad-ui
"$cli" run "$here/ui-scripts/pipe-open-edge.json" --save "$work/pipe-open-edge.mitcad" || exit 1
# No hints in the message band: they move the panel's logged rows as they fade.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[view]\nmessageBandHints=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/pipe-open-edge.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Pipe open edge driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'every step passed'
ui_finish 'UI Pipe, Sweep and Loft along open edges of surface bodies'
