#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/TestDriver.cpp core/model/src/document/reparent.rs
# check-all sources: core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/browser-reparent.json tools/ui-scripts/browser-reparent-check.json
# check-all sources: tools/ui-scripts/browser-reparent.mitcad-ui tools/ui-scripts/linked-design-part.json
# A component's parent changed by a drag in the Browser (mitcad#3194)
# through the real UI (tools/ui-scripts/browser-reparent.mitcad-ui) on a
# design mitcad-cli makes in the folder of a linked part
# (tools/ui-scripts/browser-reparent.json, linked-design-part.json):
#   - Pin:1 dragged into Base:1, its name in the allowed color before the
#     release; one undo step, undone.
#   - Refused before the release with the model's reason in the note: a
#     component placed twice, a linked design, a component placed in the
#     dragged one; nothing changes.
#   - A drop onto the current parent's row still takes a component out of
#     its folder.
#   - Pin:1 onto the root's row; saved and opened again: its box where it
#     was in the design (browser-reparent-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-reparent-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-browser-reparent.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/browser-reparent.mitcad
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/linked-design-part.json" --save "$work/part.mitcad" > "$work/part.log" 2>&1 || {
  cat "$work/part.log"
  ui_fail 'mitcad-cli: the linked part'
}
# Made in the part's folder: the link is part.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/browser-reparent.json" --save "$design") > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-reparent.mitcad-ui
ui_start_app --ui=qt --no-mcp --no-recovery --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'browser-reparent: driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'browser-reparent: the drags'
"$cli" run "$here/ui-scripts/browser-reparent-check.json" --open "$design" > "$work/check.log" 2>&1 || {
  cat "$work/check.log"
  ui_fail 'the saved design does not have Pin:1 in the root where it was'
}
echo "ok   saved and opened again: Pin:1 in the root, its box where it was"
ui_finish 'UI Browser reparent'
