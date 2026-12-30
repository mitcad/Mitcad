#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJointHolder.cpp app/browser/JointHolderQuestion.cpp app/browser/JointHolderQuestion.hpp
# check-all sources: app/files/LinkedFiles.cpp app/files/MainWindowLinks.cpp app/framework/CommandSessionVisibility.cpp
# check-all sources: app/commands/JointCommands.cpp core/model/src/features/joint.rs
# check-all sources: core/model/src/joints.rs core/model/src/document/joint_holder_reach.rs core/model-api/src/joints.rs tools/cli
# check-all sources: tools/ui-scripts/joint-holder-linked.mitcad-ui tools/ui-scripts/joint-holder-linked-switch.json
# check-all sources: tools/ui-scripts/joint-holder-linked-holder.json
# The holder question with the picks in a linked design (mitcad#4005,
# GitHub mitcad/Mitcad#1365) through the real UI: a design (Switch.mitcad,
# tools/ui-scripts/joint-holder-linked-switch.json: Base, Slider and Cap
# with three components, none joined) linked whole into a new one, rigid,
# the root active (tools/ui-scripts/joint-holder-linked-holder.json).
# Constraint Set between a part placed in Switch and one inside Cap: the
# question offers Switch:1 Flexible, never Make it in Switch, also with the
# preference "Use the component that holds both"; taken, the constraint is
# added in the root. Flexible, the same picks ask nothing, in the panel and
# selected before the command; rigid again, the selection asks before the
# panel opens, and Leave It Rigid gives the root's refusal that points to
# Flexible. Rigid Group on the bodies of two such parts (mitcad#4009) asks
# the same, and taken, the group is added in the root
# (tools/ui-scripts/joint-holder-linked.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-holder-linked-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-holder-linked.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-holder-linked.mitcad-ui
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
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'linked joint holder driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Constraint Set component asked: The two picks are in ' 'the question names the picks'
ui_expect_log 'Constraint Set component answer: make Switch:1 Flexible' 'Flexible offered and taken, never the linked design'
ui_expect_log 'Panel Constraint Set notice: Switch:1 is Flexible now' 'the panel says the placement is Flexible'
ui_expect_log 'Added constraint Constraint' 'the constraint goes into the root'
ui_expect_log 'Constraint Set component: ' 'Flexible already: nothing asked'
ui_expect_log 'Constraint Set component answer: leave Switch:1 rigid' 'the selection made before asks; Leave It Rigid'
ui_expect_log 'which is rigid; select Flexible on its row in the Browser' 'the refusal points to Flexible'
ui_expect_log 'Rigid Group component asked: The two picks are in ' "Rigid Group's question names the picks"
ui_expect_log 'Rigid Group component answer: make Switch:1 Flexible' 'Flexible offered and taken for Rigid Group'
ui_expect_log 'Panel Rigid Group notice: Switch:1 is Flexible now' "Rigid Group's panel says the placement is Flexible"
ui_expect_log 'Added rigid group ' 'the group goes into the root'
ui_expect_log 'TestDriver: done' 'the linked holder question through the UI'
ui_finish 'UI the holder question with a linked design'
