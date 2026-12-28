#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/MainWindowExplode.cpp app/motion/ExplodeViewDialog.cpp
# check-all sources: app/commands/ExplodeCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/assembly_instructions.rs core/model-api/src/assembly_instructions
# check-all sources: core/model-api/src/drawing_explode_step.rs core/model-api/src/explode.rs
# check-all sources: tools/ui-scripts/explode-view.json tools/ui-scripts/assembly-instructions.mitcad-ui
# check-all sources: tools/ui-scripts/assembly-instructions-check.json
# Assembly instructions (mitcad#7285) on macOS, the same shared script as the
# Linux and Windows tests' (tools/ui-scripts/assembly-instructions.mitcad-ui)
# on the design mitcad-cli makes (tools/ui-scripts/explode-view.json): Create
# Drawing's kind Assembly Instructions, a step's Note, Create Instructions…
# of the Explode panel and a base view's Step; the saved design checked with
# assembly-instructions-check.json.
# Usage: tools/ui-macos-assembly-instructions-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-assembly-instructions}"
UI_TIMEOUT=480
mkdir -p "$UI_OUT/files"
design=$UI_OUT/files/assembly-instructions.mitcad
"$2" run "$here/ui-scripts/explode-view.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files \
  MITCAD_TEST_INPUT=$here/ui-scripts/assembly-instructions.mitcad-ui \
  ui_run_app assembly-instructions --ui=qt --no-recovery --no-mcp --open "$design"
ui_expect_log 'TestDriver: done' 'assembly-instructions: the shared steps'
ui_expect_no_log '^TestDriver: FAIL' 'assembly-instructions: no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
if "$2" run "$here/ui-scripts/assembly-instructions-check.json" --open "$design" > "$UI_OUT/check.log" 2>&1; then
  ui_pass 'the saved design (assembly-instructions-check.json)'
else
  cat "$UI_OUT/check.log" >&2
  ui_fail 'the saved design (assembly-instructions-check.json)'
  exit 1
fi
[ "$UI_FAILURES" = 0 ] || exit 1
