#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FaceCommands.cpp app/framework/CommandSession.cpp core/model/src/features/split_body.rs
# check-all sources: tools/ui-scripts/split-body-keep-before-tool.mitcad-ui tools/ui-scripts/split-body-keep.json
# Split Body's Keep left at All Pieces keeps both pieces, set to Selected
# it keeps the piece whose dot is clicked, in one undo step (mitcad#2504);
# set to Selected before the Splitting Tool is picked it stays Selected, and
# two faces of the body being split as the tool are refused with a message
# pointing to Type Separate Pieces (mitcad#3745), through the real UI,
# tools/ui-scripts/split-body-keep-before-tool.mitcad-ui, on the design
# mitcad-cli makes (tools/ui-scripts/split-body-keep.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-split-body-keep-before-tool-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-split-body-keep-before-tool.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/split-body-keep-before-tool.mitcad-ui
"$cli" run "$here/ui-scripts/split-body-keep.json" --save "$work/split-body-keep.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/split-body-keep.mitcad"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'split body keep before tool driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Keep at All Pieces, Selected after and before the tool; faces as the tool point to Separate Pieces'
ui_finish 'UI split body keep before tool'
