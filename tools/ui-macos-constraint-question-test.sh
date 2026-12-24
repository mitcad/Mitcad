#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowConstraintQuestion.cpp app/motion/ConstraintBreakQuestion.cpp
# check-all sources: core/model/src/document/constraint_questions.rs core/model-api/src/constraint_questions.rs
# check-all sources: tools/cli tools/ui-scripts/constraint-question.mitcad-ui tools/ui-scripts/constraint-question.json
# Asking before keeping a change that moves components off assembly
# constraints that hold now (mitcad#5818) in the Qt frontend on macOS, as
# tools/ui-constraint-question-test.sh on Linux: the shared steps
# tools/ui-scripts/constraint-question.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/constraint-question.json), in the
# Floating and the Docked layout: Move/Copy of a constrained component
# across both constraint sets' rows asks first, Escape keeps nothing, OK
# asks again and Continue keeps one undo step, Undo takes it back, and a
# move along a free direction asks nothing.
# Usage: tools/ui-macos-constraint-question-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-constraint-question-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/constraint-question.mitcad
"$cli" run "$here/ui-scripts/constraint-question.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run constraint-question.json' >&2; exit 1; }
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/constraint-question.mitcad-ui \
    ui_run_app "constraint-question-$layout" --ui=qt --no-recovery --no-mcp --no-native-dialogs \
    "--chrome=$layout" --open "$design"
  ui_expect_log '^Constraint question: Constraint1, row 1 \(Align\): Second:1$' "$layout: the question names the lined-up set"
  ui_expect_log '^Constraint question: Constraint2, row 1 \(Align\): Second:1$' "$layout: the question names the spacing set"
  ui_expect_log '^Constraint question: Cancel, nothing kept$' "$layout: Escape keeps nothing"
  ui_expect_log '^Constraint question: Continue$' "$layout: Continue keeps the move"
  ui_expect_log '^TestDriver: done' "$layout: asked before a move off assembly constraints"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed constraint question assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt asking before a move off assembly constraints'
