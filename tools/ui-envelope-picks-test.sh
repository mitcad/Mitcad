#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/EnvelopeCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/envelope.rs core/model/src/features/envelope
# check-all sources: tools/ui-scripts/envelope-picks.mitcad-ui tools/ui-scripts/envelope-picks.json
# check-all sources: tools/cli
# Envelope's Box shape round one picked face (mitcad#7911, GitHub #2095)
# through the real UI, the input script tools/ui-scripts/envelope-picks.mitcad-ui
# on a design that mitcad-cli makes (tools/ui-scripts/envelope-picks.json): a
# block with a rounded edge. The rounding's face picked under Box is boxed by
# itself, Wrap refuses it in words, and the envelope opens for editing with
# the face.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-envelope-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-envelope-picks.XXXXXX") || exit 2
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/envelope-picks.mitcad-ui
"$cli" run "$here/ui-scripts/envelope-picks.json" --save "$work/rounded.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/rounded.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'envelope picks driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'a picked face is boxed, refused by Wrap and edited'
ui_finish 'UI Envelope round picked geometry'
