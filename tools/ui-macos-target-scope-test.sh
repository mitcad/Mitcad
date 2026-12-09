#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/InputPicks.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandSessionAuto.cpp app/framework/CommandItemText.cpp
# check-all sources: app/commands/CommandSupport.cpp app/commands/ExtrudeCommands.cpp app/commands/HoleCommands.cpp
# check-all sources: tools/ui-scripts/target-scope.mitcad-ui tools/ui-scripts/target-scope.json tools/cli
# check-all sources: tools/ui-scripts/target-names.mitcad-ui tools/ui-scripts/target-names.json
# An operation's target bodies in a row of their own (mitcad#3545): the
# shared input script tools/ui-scripts/target-scope.mitcad-ui of
# tools/ui-target-scope-test.sh in the Qt frontend; then the targets by
# their Browser names (mitcad#3823), tools/ui-scripts/target-names.mitcad-ui.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-target-scope-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/target-scope.json" --save "$MITCAD_TEST_WORK/target-scope.mitcad" || exit 1
"$cli" run "$here/ui-scripts/target-names.json" --save "$MITCAD_TEST_WORK/target-names.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/target-scope.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app target-scope --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/target-scope.mitcad"
ui_expect_log '^Panel Extrude picks objects shown: All eligible bodies$' 'the automatic scope listed'
ui_expect_log '^Panel Extrude picks objects shown: 1\. Body1; 2\. Body2$' 'the picks listed by name'
ui_expect_log '^TestDriver: done' "the target row's scope, picks and list"
ui_expect_no_log 'TestDriver: FAIL' 'no failed target scope assertion'
MITCAD_TEST_INPUT=$here/ui-scripts/target-names.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app target-names --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/target-names.mitcad"
ui_expect_log '^Panel Extrude picks objects shown: 1\. master$' "the automatic Join's target by name"
ui_expect_log '^Panel Extrude picks objects shown: 1\. lid$' 'another target in its place by name'
ui_expect_log '^Panel Extrude picks objects shown: 1\. master; 2\. lid$' 'both automatic targets by name'
ui_expect_log '^Panel Extrude picks objects shown: 1\. lid; 2\. master$' 'the picks by name, in their order'
ui_expect_log '^TestDriver: done' 'the targets by their Browser names'
ui_expect_no_log 'TestDriver: FAIL' 'no failed target name assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt target scope'
