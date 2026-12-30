#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJointHolder.cpp app/MainWindowActivate.cpp app/browser/JointHolderQuestion.cpp
# check-all sources: app/browser/JointHolderQuestion.hpp app/commands/JointCommands.cpp app/view/ViewController.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionVisibility.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/joints.rs core/model-api/src/joints.rs
# check-all sources: tools/ui-scripts/joint-holder-reported.mitcad-ui tools/ui-joint-lib.sh
# check-all sources: app/framework/ViewGhosts.hpp app/framework/Command.hpp app/OcctViewer.cpp
# Joint's picks under another component than the active one (mitcad#1856) on
# the reported design of GitHub mitcad/Mitcad#344 (MITCAD_MITCAD_REPORTED,
# github-344/; never committed; without it the test exits 77, which the
# check counts as skipped): with its roller active, a Joint from the
# roller's tube to a shaft of the frame asks, and Make it in mounts the
# roller, also when both are selected before Joint starts
# (tools/ui-scripts/joint-holder-reported.mitcad-ui). On a design of
# mitcad-cli: ui-joint-holder-test.sh.
#
# Limit (mitcad#4686): the driver has PART_LIMIT wall-clock seconds, 900
# (for a check's load on a software renderer) times MITCAD_TEST_TIME_SCALE
# (tools/test-time-scale.sh). Over it the test prints the step it was in, how
# long ago the app last logged, its slowest driver steps and the app's
# threads (state, kernel wait, CPU over 3 s), which tell a computation that
# goes on from a thread that waits. The hang watchdog is on
# (MITCAD_HANG_WATCHDOG_MS: "UI not responding" lines in the app's log).
#
# Left out of the log: where a click would hit what an input refuses
# (MITCAD_LOG_REFUSED_PICKS=0), a search over every face, edge and vertex
# shown, tried twice, that took minutes at each Joint input of this design;
# and the pick places of all but what the script clicks
# (MITCAD_LOG_PICKS_ONLY, mitcad#5736). No step reads either.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-holder-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-joint-lib.sh"
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2
PART_LIMIT=$((900 * TIME_SCALE))
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-holder-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
reported_in_zip github-344 "$work"

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-holder-reported.mitcad-ui
export MITCAD_LOG_REFUSED_PICKS=0
# A UI thread that stops answering logs it (HangWatchdog.hpp), with room for
# the slow steps of a software renderer.
export MITCAD_HANG_WATCHDOG_MS=20000
# Pick places only for what the script clicks, the tube's faces in the
# roller and the frame's shaft faces (mitcad#5736).
export MITCAD_LOG_PICKS_ONLY='face (F23[.]b0/[^ ]+ in O14/O8|F16[.]b0/[^ ]+ in O[56]) at '
ui_start_display
UI_WINDOW_WAIT=180 ui_start_app --ui=qt --no-mcp --open "$REPORTED"
wait_part "$PART_LIMIT" "the reported design's driver timed out"
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Joint component asked: ' 'asked for the reported roller'
ui_expect_log 'Joint component answer: make it in ' 'Make it in the component that holds both'
ui_expect_log ', which holds the picks' 'the roller mounted by a joint in the root'
ui_expect_log 'Joint component of the selection made before it: 2 pick(s)' 'asked for the tube and the shaft selected before Joint'
ui_expect_log 'TestDriver: done' 'the reported mount succeeds through the question'
UI_RUNNER=""
ui_finish "UI the component that holds the joint's picks, on the reported design"
