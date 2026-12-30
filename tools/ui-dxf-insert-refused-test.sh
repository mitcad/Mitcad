#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowFiles.cpp app/framework/UndoSteps.cpp app/framework/UndoSteps.hpp
# check-all sources: tools/ui-scripts/dxf-insert-refused.mitcad-ui
# A DXF drawing refused after its new sketch is made (mitcad#6469): the
# sketch is taken back as if never made, so Redo stays disabled; the same
# drawing inserted and undone is on Redo. The steps are in
# tools/ui-scripts/dxf-insert-refused.mitcad-ui, one start of the
# application in the Floating layout (nothing of it depends on the layout).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-dxf-insert-refused-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-dxf-insert-refused.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/dxf-insert-refused.mitcad-ui
export MITCAD_TEST_WORK=$work

# A 60 x 40 rectangle in millimetres, and a copy the script puts back.
tr ' ' '\n' > "$work/plate.dxf" << 'EOF'
0 SECTION 2 HEADER 9 $INSUNITS 70 4 0 ENDSEC 0 SECTION 2 ENTITIES
0 LINE 8 0 10 0 20 0 11 60 21 0 0 LINE 8 0 10 60 20 0 11 60 21 40
0 LINE 8 0 10 60 20 40 11 0 21 40 0 LINE 8 0 10 0 20 40 11 0 21 0
0 ENDSEC 0 EOF
EOF
cp "$work/plate.dxf" "$work/kept.dxf"

ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "a refused drawing leaves no sketch, no undo step and nothing on Redo"
ui_finish 'UI Insert DXF refused'
