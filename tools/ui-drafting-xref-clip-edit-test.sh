#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_xref.rs core/model-api/src/drafting_xref_edit.rs core/drafting/src/xref.rs core/drafting/src/xref core/drafting/src/command/xref_cmds.rs core/drafting/src/command/xref_edit_cmds.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui tools/ui-scripts/drafting-xref.json tools/ui-scripts/drafting-xref-site.json
# 2D drafting external references clipped, opened and edited in place
# (mitcad#5215) through the real UI, the shared input script
# tools/ui-scripts/drafting-xref-clip-edit.mitcad-ui (also run by
# tools/ui-windows-drafting-xref-clip-edit-test.ps1 and
# tools/ui-macos-drafting-xref-clip-edit-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-xref.json: Drawing1, empty),
# saved beside site.dxf and a read-only copy of it, locked.dxf: site
# clipped and inverted, Edit Reference refused on locked, a line saved
# into site.dxf with Edit Reference and Close Reference, Open Reference
# opening site.dxf in a tab of its own.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-xref-clip-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-xref-clip-edit.XXXXXX")
trap 'ui_cleanup; chmod -R u+w -- "${work:?}"; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-xref.json" --save "$work/drafting.mitcad" || exit 1
# The referenced drawing, written as site.dxf beside the design, and its
# read-only copy.
"$cli" run "$here/ui-scripts/drafting-xref-site.json" --save "$work/site.mitcad" || exit 1
"$cli" convert "$work/site.mitcad" "$work/site.dxf" || exit 1
cp "$work/site.dxf" "$work/locked.dxf" || exit 1
chmod a-w "$work/locked.dxf" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-xref-clip-edit.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting external references clip and edit driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"message":"Clipped 1 reference.' 'the reference was clipped'
ui_expect_log 'drawing file locked.dxf is read-only' 'the read-only file was refused in words'
ui_expect_log '"message":"Saved site into site.dxf' 'the edit was saved into the file'
ui_expect_log 'Opened site.dxf as the drawing' 'Open Reference opened the file'
ui_expect_log 'TestDriver: done' 'the references were clipped, edited and opened'
[ -f "$work/site.bak" ] || { ui_fail 'the previous content of site.dxf was not kept as site.bak'; exit 1; }
ui_finish 'UI drafting external references clipped, opened and edited in place'
