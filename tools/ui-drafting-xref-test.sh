#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/drafting/src/xref.rs core/drafting/src/command/xref_cmds.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref.mitcad-ui tools/ui-scripts/drafting-xref.json tools/ui-scripts/drafting-xref-site.json
# 2D drafting external references (mitcad#4755) through the real UI, the
# shared input script tools/ui-scripts/drafting-xref.mitcad-ui (also run
# by tools/ui-windows-drafting-xref-test.ps1 and
# tools/ui-macos-drafting-xref-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-xref.json: Drawing1, empty), saved
# beside a second drawing site.dxf: the drawing attached with XATTACH,
# reloaded and bound with XREF, all typed at the command line.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-xref-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-xref.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-xref.json" --save "$work/drafting.mitcad" || exit 1
# The second drawing, written as site.dxf beside the design.
"$cli" run "$here/ui-scripts/drafting-xref-site.json" --save "$work/site.mitcad" || exit 1
"$cli" convert "$work/site.mitcad" "$work/site.dxf" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-xref.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting external references driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"undo":"Attach External Reference in the model space of Drawing1"' 'the drawing was attached'
ui_expect_log '"undo":"External References in the model space of Drawing1"' 'the reference was reloaded and bound'
ui_expect_log 'TestDriver: done' 'the drawing took the external reference'
ui_finish 'UI drafting external references'
