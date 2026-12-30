#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowConstraintQuestion.cpp app/motion/ConstraintBreakQuestion.cpp
# check-all sources: app/commands/ConstraintTypeChoice.hpp
# check-all sources: app/motion/ConstraintBreakQuestion.hpp app/MainWindow.cpp app/MainWindowMovement.cpp
# check-all sources: app/commands/MoveCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/constraint_questions.rs core/model-api/src/constraint_questions.rs
# check-all sources: core/model/src/recompute/moved_off.rs tools/cli
# check-all sources: tools/ui-scripts/constraint-question.mitcad-ui tools/ui-scripts/constraint-question.json
# Asking before keeping a change that moves components off assembly
# constraints that hold now (mitcad#5818, GitHub mitcad/Mitcad#1828),
# through the real UI: the shared input script
# tools/ui-scripts/constraint-question.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/constraint-question.json), in the Floating and the
# Docked layout. Move/Copy of a constrained component across both constraint
# sets' rows, Enter while the preview is pending: the question names both sets;
# Escape keeps nothing; OK asks again and Continue keeps one undo step; Undo
# takes it back; a move along a free direction asks nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-constraint-question-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-constraint-question.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/constraint-question.json" --save "$work/constraint-question.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/constraint-question.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display

# layout NAME [ARGS...]: the script in one layout.
layout() {
  local name=$1
  shift
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/constraint-question.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the constraint question driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Constraint question: Constraint1, row 1 (Align): Second:1' \
    "$name: the question names the lined-up set"
  ui_expect_log 'Constraint question: Constraint2, row 1 (Align): Second:1' \
    "$name: the question names the spacing set"
  ui_expect_log 'Constraint question: Cancel, nothing kept' "$name: Escape keeps nothing"
  ui_expect_log 'Constraint question: Continue' "$name: Continue keeps the move"
  ui_expect_log 'TestDriver: done' "$name: asked before a move off assembly constraints"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  layout "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  layout "Docked" --chrome=docked
fi
ui_finish 'UI asking before a move off assembly constraints'
