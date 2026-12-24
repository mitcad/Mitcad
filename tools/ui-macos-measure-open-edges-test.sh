#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/OpeningEdges.cpp app/OcctViewer.cpp tools/cli
# Measure picks and measures single open edges of surface bodies
# (mitcad#6374): the shared tools/ui-scripts/measure-open-edges.mitcad-ui in
# the shared Qt UI, as tools/ui-measure-open-edges-test.sh runs it on Linux
# (the script's ctrl is Qt's Control modifier, the Cmd key on macOS).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-measure-open-edges-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=230
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/measure-open-edges.json" --save "$MITCAD_TEST_WORK/open-edges.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/measure-open-edges.mitcad-ui \
  ui_run_app measure-open-edges --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/open-edges.mitcad"
ui_expect_log '^TestDriver: done' 'open edges picked and measured alone, in a pair, added up and on the selection card'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Measure assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Measure on open edges of surface bodies'
