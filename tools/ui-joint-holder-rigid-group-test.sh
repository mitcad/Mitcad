#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJointHolder.cpp app/browser/JointHolderQuestion.cpp app/browser/JointHolderQuestion.hpp
# check-all sources: app/commands/JointCommands.cpp core/model/src/joints.rs core/model/src/features/joint.rs
# check-all sources: core/model/src/document/joint_holder_reach.rs core/model-api/src/joints.rs tools/cli
# check-all sources: tools/ui-scripts/joint-holder-rigid-group.mitcad-ui tools/ui-scripts/joint-holder-linked-switch.json
# check-all sources: tools/ui-scripts/joint-holder-linked-holder.json
# Rigid Group with the picks in a linked design (mitcad#4009, follow-up of
# mitcad#4005) through the real UI, on the fixture of
# tools/ui-joint-holder-linked-test.sh: a design (Switch.mitcad, Base,
# Slider and Cap with three components, none joined) linked whole into a
# new one, rigid, the root active. Rigid Group on a body of a part placed in
# Switch and one inside Cap: the question offers Switch:1 Flexible as it
# does for Joint, never Make it in Switch, also with the preference "Use the
# component that holds both"; taken, the group is added in the root.
# Flexible, the same picks ask nothing
# (tools/ui-scripts/joint-holder-rigid-group.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-holder-rigid-group-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
# The work folder stays under build/ (git-ignored).
work=$(mktemp -d "$root/build/ui-joint-holder-rigid-group.XXXXXX")
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-holder-rigid-group.mitcad-ui
"$cli" run "$here/ui-scripts/joint-holder-linked-switch.json" --save "$work/Switch.mitcad" || exit 1
# The new design made in the linked design's folder: the link is Switch.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/joint-holder-linked-holder.json" --save "$work/assembly.mitcad") ||
  exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/assembly.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'rigid group holder driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Rigid Group component asked: The two picks are in ' 'the question names the picks'
ui_expect_log 'Rigid Group component answer: make Switch:1 Flexible' 'Flexible offered and taken, never the linked design'
ui_expect_log 'Panel Rigid Group notice: Switch:1 is Flexible now' 'the panel says the placement is Flexible'
ui_expect_log 'Added rigid group ' 'the group goes into the root'
ui_expect_log 'Rigid Group component: ' 'Flexible already: nothing asked'
ui_expect_log 'TestDriver: done' 'the rigid group holder question through the UI'
ui_finish 'UI the holder question for Rigid Group with a linked design'
