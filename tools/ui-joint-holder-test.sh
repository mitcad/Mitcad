#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJointHolder.cpp app/MainWindowActivate.cpp app/browser/JointHolderQuestion.cpp
# check-all sources: app/browser/JointHolderQuestion.hpp app/commands/JointCommands.cpp app/view/ViewController.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionVisibility.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/joints.rs core/model-api/src/joints.rs tools/cli
# check-all sources: tools/ui-scripts/joint-holder.mitcad-ui tools/ui-scripts/joint-holder.json
# check-all sources: tools/ui-joint-lib.sh app/framework/ViewGhosts.hpp app/framework/Command.hpp app/OcctViewer.cpp
# Joint's picks under another component than the active one (mitcad#1856,
# GitHub mitcad/Mitcad#344) through the real UI, the shared input script
# tools/ui-scripts/joint-holder.mitcad-ui (also run by the Windows and
# macOS wrappers) on a design that mitcad-cli makes
# (tools/ui-scripts/joint-holder.json), like the reported one: a roller
# sub-assembly with its own joint and rigid group beside a grounded frame,
# the roller active. A Joint from a roller part to the frame asks whether
# to make it in the root, which holds both picks; Make it in mounts the
# roller whole, the roller staying active. Don't ask again sets the
# preference (no question the next time); Preferences > Assembly sets it
# back to Ask, and Keep Roller keeps the joint in the roller, which refuses
# the frame's face. Last, Tube's and Frame's faces selected before Joint
# starts get the same question before the panel opens (mitcad#1864). Then,
# with the root active, Joint, As-Built Joint and Constraint Set
# between two parts of one sub-assembly (mitcad#2027, GitHub
# mitcad/Mitcad#457): side A's ghost covers only its own occurrence's
# bodies, B is picked beside it and the question offers the sub-assembly.
#
# The reported design itself: ui-joint-holder-reported-test.sh.
#
# Limit (mitcad#4686): the driver has PART_LIMIT wall-clock seconds, 600
# times MITCAD_TEST_TIME_SCALE (tools/test-time-scale.sh). Over it the test
# prints the step it was in, how long ago the app last logged, its slowest
# driver steps and the app's threads (ui-joint-lib.sh, part_timed_out). A
# passed test's slow steps are in the check's own table (ui_slow_report).
#
# Left out of the log: where a click would hit what an input refuses
# (MITCAD_LOG_REFUSED_PICKS=0), a search over every face, edge and vertex
# shown, tried twice. No step reads it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-holder-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-joint-lib.sh"
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2
PART_LIMIT=$((600 * TIME_SCALE))
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-holder.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-holder.mitcad-ui
# No "Pick refused" lines: no step reads them (above).
export MITCAD_LOG_REFUSED_PICKS=0

"$cli" run "$here/ui-scripts/joint-holder.json" --save "$work/joint-holder.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/joint-holder.mitcad"
wait_part "$PART_LIMIT" 'joint holder driver timed out'
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Joint component asked: The two picks are in Roller and in Frame.' 'the question names the picks'"'"' components'
ui_expect_log 'Joint component answer: make it in ' 'Make it in the root'
ui_expect_log 'Panel Joint notice: Joint goes into ' 'the panel says where the joint goes'
ui_expect_log ', which holds the picks' 'OK made the joint in the root'
ui_expect_log 'Preferences: when the picks are in another component holder' "Don't ask again set the preference"
ui_expect_log 'Joint component by the preference: ' 'the next joint asked nothing'
ui_expect_log 'Preferences: when the picks are in another component ask' 'Preferences set it back to Ask'
ui_expect_log 'Joint component answer: keep Roller' 'asked again, Keep Roller'
ui_expect_log 'Panel Joint error: Select geometry inside Roller, the component the joint goes into.' \
  'kept in Roller, the frame'"'"'s face is refused'
ui_expect_log 'Joint component of the selection made before it: 2 pick(s)' 'the selection made before Joint is asked about'
ui_expect_log 'View ghosts: only O6/O7 (1 body)' 'side A inside the sub-assembly ghosts only its own body'
ui_expect_log 'View ghosts: only O6 (1 body)' "the sub-assembly's own body ghosts only itself"
ui_expect_log 'Joint component answer: make it in Carrier' 'Make it in the sub-assembly that holds both'
ui_expect_log 'As-Built Joint component answer: make it in Carrier' 'As-Built Joint asks for the sub-assembly'
ui_expect_log 'Constraint Set component answer: make it in Carrier' 'Constraint Set asks for the sub-assembly'
ui_expect_log 'TestDriver: done' 'the joint goes into the component that holds its picks'
UI_RUNNER=""
ui_finish 'UI the component that holds the joint'"'"'s picks'
