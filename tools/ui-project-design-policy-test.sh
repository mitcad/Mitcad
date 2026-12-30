#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/ProjectDesignPolicySection.cpp app/files/OwnDesignPresets.cpp
# check-all sources: app/files/NewDesignPreset.cpp app/files/ProjectSettings.cpp app/browser/PolicyDialog.cpp
# check-all sources: app/projects/MainWindowProjectsPanel.cpp core/model/src/project_policy.rs
# check-all sources: core/model/src/document/policy.rs core/model-api/src/policy.rs core/vcs/src/projects
# A project's design policy through the real UI (mitcad#4973), driven by the
# test driver (app/framework/TestDriver.hpp) in Floating and in Docked. A
# Local project, Shop, holds a Hybrid design (frame) made with mitcad-cli.
#   1. Floating: Project Settings shows no design policy; the Default preset
#      list set to Hybrid, then Assembly (soft, a version each); Enforce
#      with Assembly alone reports frame as not matching; Component allowed
#      too. New Design asks with the two allowed presets only, Assembly the
#      default; Component makes Design1. Its Design Policy (Root) has
#      Hybrid unavailable; Components turned on is refused there, with OK
#      disabled, and off again accepted. Component no longer allowed: Quick
#      New makes Design2 as Assembly without the question. Soft again: Quick
#      New asks with every preset, Assembly the default button (Enter).
#   2. Docked, with Design1 open: Project Settings shows the soft policy
#      and no design that does not match; Enforce reports Design1 and frame,
#      Component allowed leaves frame; New Design… asks with the allowed
#      presets and Esc makes nothing; Design1's Design Policy as in 1.
# The log lines: app/COMMANDS.md, "A project's design policy and own
# presets".
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-project-design-policy-test.sh

# Its driver scripts read no pixels and save no picture (mitcad#7633); the
# library cannot tell, as a variable names them.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
source "$(dirname "$0")/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# The question itself: the preference decides, Ask every time.
unset MITCAD_DESIGN_PRESET

WORK=$(mktemp -d /tmp/mitcad-ui-project-design-policy.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export HOME=$WORK/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
AUTHOR="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$WORK/projects
SHOP=$MITCAD_PROJECTS_DIR/Shop

cli() {
  "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $*"; }
}

echo "--- A project with a Hybrid design"
mkdir -p "$MITCAD_PROJECTS_DIR"
cli project init "$SHOP" --author "$AUTHOR"
printf '%s\n' '[{"cmd": "create_component", "name": "Bolt", "activate": false}]' > "$WORK/frame.json"
cli run "$WORK/frame.json" --save "$SHOP/frame.mitcad"
cli version save "$SHOP/frame.mitcad" -m "Add frame" --author "$AUTHOR"
echo "ok   the project is made"

# The Projects panel shown at the start (new designs are named in it).
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

ui_start_display

# settings_open: Project Settings of the current project, given the keys.
settings_open() {
  echo 'mark'
  echo 'command file.project_settings'
  echo "focus-dialog '^Project Settings - Shop\$'"
}

# settings_close: Esc closes it.
settings_close() {
  echo 'key Escape'
  echo "expect-dialog-gone '^Project Settings - Shop\$'"
  echo 'focus-main'
}

# named design: the name the Projects panel proposes taken with Enter.
named() {
  echo "wait-log 'Projects panel: naming a new design in Shop: ' 20"
  echo 'focus-main'
  echo 'key Return'
  echo "wait-log 'New Design: made .*/Shop/$1[.]mitcad' 30"
  echo 'wait-idle'
}

# policy_dialog: Design Policy of the active Root (a Component design) under
# the enforced policy that allows Assembly and Component: Hybrid
# unavailable; Components turned on is refused, off again accepted; Esc.
policy_dialog() {
  echo 'mark'
  echo 'command assembly.policy'
  echo "focus-dialog '^Design Policy of Root\$'"
  echo "expect-log 'Design Policy presets of Root: hybrid unavailable'"
  echo 'expect-mnemonics-unique'
  echo "expect-log 'Policy dialog Root: part; [^;]*\$'"
  echo 'mark'
  echo 'key alt+c'
  echo "expect-log \"Policy dialog Root: custom; .*components allowed.*; refused by the project's design policy\""
  echo 'mark'
  echo 'key alt+c'
  echo "expect-log 'Policy dialog Root: part; [^;]*\$'"
  echo 'key Escape'
  echo "expect-log 'Design Policy dialog closed without a change'"
  echo 'focus-main'
}

# run_driver name: the app runs the script $WORK/<name>.mitcad-ui to its
# end (the driver closes it), then its log is checked.
run_driver() {
  local name=$1
  shift
  export MITCAD_TEST_WORK=$WORK MITCAD_TEST_INPUT=$WORK/$name.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the driver timed out"
  wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "$name: the app failed"; }
  cp -f "$UI_LOG" "$WORK/$name.log"
  grep -q 'TestDriver: done' "$UI_LOG" || { grep 'TestDriver' "$UI_LOG" | tail -20 >&2; ui_fail "$name: not done"; }
  echo "ok   $name"
  unset MITCAD_TEST_INPUT
}

# In the Docked twin too: its pass opens Design1, which this one makes, and
# starts from the project's soft policy and the designs it leaves (mitcad#7779).
echo "--- 1. Floating: the section, New Design and Quick New, Design Policy"
{
  echo '# SPDX-License-Identifier: MIT'
  echo 'wait-idle'
  settings_open
  echo "expect-log 'Project Settings design policy: none; 0 of 1 designs do not match' 20"
  # The default preset: Hybrid, then Assembly, each a version (soft).
  echo 'mark'
  echo 'focus-widget projectDesignPolicyDefault'
  echo 'key Down'
  echo "wait-log 'Project Settings: design policy hybrid, soft, recorded: [0-9a-f]{7}' 20"
  echo 'mark'
  echo 'key Down'
  echo "wait-log 'Project Settings: design policy assembly, soft, recorded: [0-9a-f]{7}' 20"
  echo "wait-log 'Project Settings design policy: Assembly [(]soft[)]; 0 of 1 designs do not match' 20"
  # Enforced with Assembly alone: frame does not match.
  echo 'mark'
  echo 'focus-widget projectDesignPolicyEnforced'
  echo 'key space'
  echo "wait-log 'Project Settings: design policy assembly, enforced, recorded: [0-9a-f]{7}' 20"
  echo "wait-log 'Project Settings design policy: Assembly, enforced: Assembly; 1 of 1 designs do not match: frame[.]mitcad [(]Hybrid[)]' 20"
  # Component allowed too.
  echo 'mark'
  echo 'focus-widget projectDesignPolicyAllowed_part'
  echo 'key space'
  echo "wait-log 'Project Settings design policy: Assembly, enforced: Assembly or Component; 1 of 1 designs do not match' 20"
  settings_close
  # New Design: the allowed presets only, Assembly the default.
  echo 'mark'
  echo 'command file.new_design'
  echo "wait-log \"New Design preset question of the project's design policy: assembly, part; default assembly\" 20"
  echo "focus-dialog '^New Design\$'"
  echo "button '^Component\$' newDesignPresetComponent"
  echo "wait-log \"New Design preset: part [(]asked, the project's design policy[)]\" 20"
  named Design1
  policy_dialog
  # Component no longer allowed: Assembly without the question.
  settings_open
  echo 'focus-widget projectDesignPolicyAllowed_part'
  echo 'key space'
  echo "wait-log 'Project Settings design policy: Assembly, enforced: Assembly; 2 of 2 designs do not match' 20"
  settings_close
  echo 'mark'
  echo 'command file.new_design'
  echo "wait-log \"New Design preset: assembly [(]the project's design policy[)]\" 20"
  named Design2
  # Soft again: every preset, Assembly the default button.
  settings_open
  echo 'focus-widget projectDesignPolicyEnforced'
  echo 'key space'
  echo "wait-log 'Project Settings design policy: Assembly [(]soft[)]; 0 of 3 designs do not match' 20"
  settings_close
  echo 'mark'
  echo 'command file.new_design'
  echo "wait-log \"New Design preset question of the project's design policy: hybrid, assembly, part, drawing; default assembly\" 20"
  echo "focus-dialog '^New Design\$'"
  echo 'key Return'
  echo "wait-log \"New Design preset: assembly [(]asked, the project's design policy[)]\" 20"
  named Design3
  echo "expect-never 'TestDriver: FAIL'"
} > "$WORK/floating.mitcad-ui"
run_driver floating --chrome=floating --open "$SHOP/frame.mitcad"
for design in Design1 Design2 Design3; do
  [ -f "$SHOP/$design.mitcad" ] || ui_fail "$design.mitcad was not made"
done
grep -q '"root_policy"' "$SHOP/Design1.mitcad" || ui_fail "Design1 has the general defaults, not Component"
echo "ok   the designs are made"

echo "--- 2. Docked: the report, New Design… canceled, Design Policy"
{
  echo '# SPDX-License-Identifier: MIT'
  echo 'wait-idle'
  settings_open
  echo "expect-log 'Project Settings design policy: Assembly [(]soft[)]; 0 of 4 designs do not match' 20"
  echo 'mark'
  echo 'focus-widget projectDesignPolicyEnforced'
  echo 'key space'
  echo "wait-log 'Project Settings design policy: Assembly, enforced: Assembly; 2 of 4 designs do not match: Design1[.]mitcad [(]Component[)], frame[.]mitcad [(]Hybrid[)]' 20"
  echo 'mark'
  echo 'focus-widget projectDesignPolicyAllowed_part'
  echo 'key space'
  echo "wait-log 'Project Settings design policy: Assembly, enforced: Assembly or Component; 1 of 4 designs do not match: frame[.]mitcad [(]Hybrid[)]' 20"
  settings_close
  echo 'mark'
  echo 'command file.new_with_preset'
  echo "wait-log \"New Design preset question of the project's design policy: assembly, part; default assembly\" 20"
  echo "focus-dialog '^New Design\$'"
  echo 'key Escape'
  echo "wait-log 'New Design preset: canceled' 20"
  echo 'focus-main'
  policy_dialog
  echo "expect-never 'TestDriver: FAIL'"
} > "$WORK/docked.mitcad-ui"
if ui_layout_part docked; then
  run_driver docked --chrome=docked --open "$SHOP/Design1.mitcad"
  [ ! -f "$SHOP/Design4.mitcad" ] || ui_fail "a design was made after the question was canceled"
  echo "ok   nothing made after Esc"
fi

ui_finish "UI project design policy test"
