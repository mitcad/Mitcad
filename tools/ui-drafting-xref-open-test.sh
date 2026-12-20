#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/xref.rs core/drafting/src/clipboard.rs
# check-all sources: tools/ui-scripts/drafting-xref-open.mitcad-ui tools/ui-scripts/drafting-xref-site.json
# External references loaded when a DXF file opens (mitcad#5192) through
# the real UI, the shared input script
# tools/ui-scripts/drafting-xref-open.mitcad-ui (also run by
# tools/ui-windows-drafting-xref-open-test.ps1 and
# tools/ui-macos-drafting-xref-open-test.sh) on a DXF file written here
# with two external references: one whose file mitcad-cli writes beside it
# (tools/ui-scripts/drafting-xref-site.json), one whose file is not there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-xref-open-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-xref-open.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The referenced drawing, written as site.dxf.
"$cli" run "$here/ui-scripts/drafting-xref-site.json" --save "$work/site.mitcad" || exit 1
"$cli" convert "$work/site.mitcad" "$work/site.dxf" || exit 1
# The file opened: references of site.dxf and of gone.dxf (not there).
printf '%s\n' 0 SECTION 2 HEADER 9 '$INSUNITS' 70 4 0 ENDSEC \
  0 SECTION 2 BLOCKS \
  0 BLOCK 8 0 2 site 70 4 10 0 20 0 30 0 3 site 1 site.dxf 0 ENDBLK 8 0 \
  0 BLOCK 8 0 2 gone 70 4 10 0 20 0 30 0 3 gone 1 gone.dxf 0 ENDBLK 8 0 \
  0 ENDSEC 0 SECTION 2 ENTITIES \
  0 INSERT 8 0 2 site 10 0 20 0 0 INSERT 8 0 2 gone 10 0 20 0 \
  0 ENDSEC 0 EOF > "$work/host.dxf"
export MITCAD_DRAFTING_DXF=$work/host.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-xref-open.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting external references on opening driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Opened host.dxf: 1 external references loaded, 1 not found' 'the reference found was loaded'
ui_expect_log 'warning 1 external reference' 'the reference not found was said in words'
ui_expect_log 'TestDriver: done' 'the drawing opened with its references'
ui_finish 'UI drafting external references on opening'
