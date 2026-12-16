#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/EnvelopeCommands.cpp core/model/src/features/envelope.rs
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/envelope-box.mitcad-ui tools/ui-scripts/envelope-box.json
# Envelope's Box shape (mitcad#5019) through the real UI: the input script
# tools/ui-scripts/envelope-box.mitcad-ui on a turned L bracket that
# mitcad-cli makes (tools/ui-scripts/envelope-box.json). Shape Box with
# Offset 5 mm previews and commits the box touching the bracket's extremes
# grown by 5 mm; edited from the timeline, Offset per Side with the bottom
# at 0 mm and Round To 10 mm give 120 x 100 x 70 mm; Undo brings the first
# box back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-envelope-box-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-envelope-box.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/envelope-box.json" --save "$work/envelope-box.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the bracket'; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/envelope-box.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/envelope-box.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Envelope box driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Preview Envelope: ok, info: box 116.603 × 94.641 × 70 mm' 'Shape Box with Offset 5 mm previewed the bracket'"'"'s box'
ui_expect_log 'Preview Envelope: ok, info: box 120 × 100 × 70 mm' 'per-side offsets and Round To were applied on edit'
ui_expect_log 'TestDriver: done' 'the Box shape was made, edited and undone through the panel'
ui_finish 'UI Envelope box'
