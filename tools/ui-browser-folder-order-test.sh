#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/TestDriver.cpp core/model-commands/src/document/folder_order.rs
# check-all sources: core/model/src/document/folder_order.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/browser-folder-order.json tools/ui-scripts/browser-folder-order-check.json
# check-all sources: tools/ui-scripts/browser-folder-order.mitcad-ui
# The order of the Browser's folders (mitcad#8211) through the real UI, the
# shared input script tools/ui-scripts/browser-folder-order.mitcad-ui on a
# design mitcad-cli makes (tools/ui-scripts/browser-folder-order.json): a
# folder of bodies dragged before another, Order > Move Up on a folder of
# components, no Move Up on the first folder, a drop on another list's folder
# refused, Undo and Redo; the saved design keeps the order
# (browser-folder-order-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-folder-order-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-browser-folder-order.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/browser-folder-order.mitcad
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/browser-folder-order.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-folder-order.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'browser-folder-order: driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'browser-folder-order: the shared steps'
"$cli" run "$here/ui-scripts/browser-folder-order-check.json" --open "$design" > "$work/check.log" 2>&1 || {
  cat "$work/check.log"
  ui_fail 'the saved design does not keep the order of the folders'
}
echo "ok   saved with Steel, Glass, Wood and Panels, Rails, Posts in this order"
ui_finish 'UI Browser folder order'
