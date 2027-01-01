#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/ProfilePicks.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-face-click.mitcad-ui tools/ui-scripts/extrude-face-click.json
# Extrude, a click on a sketch profile, then on a body's face (mitcad#8068,
# GitHub mitcad/Mitcad#2125) through the real UI, the input script
# tools/ui-scripts/extrude-face-click.mitcad-ui on two blocks and two squares
# that mitcad-cli makes (tools/ui-scripts/extrude-face-click.json): the face
# is the extent's Object, says so under the pointer, gives way to another
# face, is taken back by one Undo, is refused where the extrusion cannot end
# and beside a typed distance; after OK the extrusion follows the face.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-face-click-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-face-click.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_HOVER=1 MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-face-click.mitcad-ui

"$cli" run "$here/ui-scripts/extrude-face-click.json" --save "$work/blocks.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/blocks.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Extrude to a clicked face: the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Extrude: a click on a profile, then on the face to end at'
ui_finish 'UI Extrude to a clicked face'
