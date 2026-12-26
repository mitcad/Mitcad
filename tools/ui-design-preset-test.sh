#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/NewDesignPreset.cpp app/files/DesignPresetIcons.hpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/PolicyDialog.cpp app/projects app/icons
# check-all sources: app/framework/AppSettings.cpp core/model/src/policy.rs core/model/src/document/policy.rs
# check-all sources: core/model/src/file core/model-leaves/src/file core/model-api/src/policy.rs core/model-api/src/components.rs
# check-all sources: core/ffi/src/projects.rs tools/cli
# Design presets through the real UI (mitcad#3547, its UI test mitcad#3621):
# the question when a design is made, the presets in the design lists, the
# Browser Root row's icon and its click, in Floating and Docked. A Local
# project of the projects folder, Shop, holds a Hybrid design with a block
# of the root's own (plate), a Hybrid design with two components placed in
# the root (frame), an Assembly design (housing), a Component design
# (bracket), all made with mitcad-cli, and a file that is no design
# (damaged).
#   1. Floating, an untitled design: Quick New (Ctrl+N) asks the preset;
#      Esc makes nothing. Hybrid makes the design with Component1:1, whose
#      Root icon opens Design Policy with Component and Drawing Only
#      unavailable (a component placed in it). Component makes the root alone (no Component1:1) with
#      the Component preset; its Root icon offers every preset, Hybrid is
#      set with OK and Undo puts Component back.
#   2. Floating, in the project: the Projects panel and File › Open from
#      Project… show each design's preset (unread for the damaged file);
#      plate's Root icon has Assembly and Drawing Only unavailable (a block
#      of the root's own), Component is set and undone; frame (opened from
#      Open from Project…) has Component and Drawing Only unavailable. Quick New asks, Assembly makes a
#      design named in the panel, and its row shows Assembly.
#   3. Docked, in the project: the lists show the new Assembly design too;
#      plate's Root icon, Cancel changes nothing. Quick New with Remember my
#      choice and Component makes a design with the root alone, whose Root
#      icon offers every preset, and its row shows Component; the next Quick
#      New takes Component without the question.
# The log lines: app/COMMANDS.md, "Design presets' question and icons".
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-design-preset-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# The question itself: neither the library's Hybrid without the question nor
# "ask", which would ask also after Remember my choice; the preference
# decides, Ask every time until the test remembers a preset.
unset MITCAD_DESIGN_PRESET

WORK=$(mktemp -d /tmp/mitcad-ui-design-preset.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export HOME=$WORK/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
AUTHOR="Ada Tester <ada@example.invalid>"
# The projects folder; the panel lists the open projects only (mitcad#2469).
export MITCAD_PROJECTS_DIR=$WORK/projects
SHOP=$MITCAD_PROJECTS_DIR/Shop

cli() {
  "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $*"; }
}

# expect_presets "prefix" description entry...: waits (up to 30 s) until the
# last line "<prefix><a> | <b> | ..." has each entry ("Shop/plate.mitcad
# hybrid"): the lists are read on a thread, after the start and each save.
expect_presets() {
  local prefix=$1 what=$2 line="" entry missing=""
  shift 2
  for _ in $(seq 1 150); do
    line=$(grep -F "$prefix" "$UI_LOG" | tail -1)
    missing=""
    for entry in "$@"; do
      [[ " | ${line#*"$prefix"} | " == *" | $entry | "* ]] || { missing=$entry; break; }
    done
    [ -z "$missing" ] && { echo "ok   $what"; return; }
    sleep 0.2
  done
  ui_fail "$what: '$missing' not in '${line:-no line \"$prefix\"}'"
}

# expect_root_preset preset description: waits (up to 20 s) until the
# Browser Root row's preset as logged last is that one ("Browser Root
# preset: part"), whether the design before had another or the same.
expect_root_preset() {
  local last=""
  for _ in $(seq 1 100); do
    last=$(grep "^Browser Root preset: " "$UI_LOG" | tail -1)
    [ "$last" = "Browser Root preset: $1" ] && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: the Root row's preset is '${last:-not logged}', not $1"
}

# root_icon "unavailable" description: a click on the Browser Root row's
# preset icon opens Design Policy for Root, with the presets that do not fit
# what Root holds now named ("assembly", "part", "drawing", "none"), and gives it the
# keyboard.
root_icon() {
  ui_mark
  ui_step "click the Root row's preset icon"  ui_click_logged "Browser preset icon Root"
  ui_expect_new "Browser Root preset icon click" "the click is the preset icon's"
  ui_expect_new "Design Policy dialog opened for Root from the preset icon" "Design Policy opens for Root"
  ui_expect_new "Design Policy presets of Root: $1 unavailable" "$2"
  ui_focus_dialog '^Design Policy of Root$'
}

# root_icon_closed: Design Policy closed with Esc, nothing changed.
root_icon_closed() {
  ui_mark
  ui_step "close Design Policy (Esc)"        ui_key Escape
  ui_expect_new "Design Policy dialog closed without a change" "closed without a change"
  ui_focus_main
}

# root_icon_set preset key name: the preset's button (its Alt key) and OK in
# the Design Policy just opened: the policy set, the Root icon follows; Undo
# (Ctrl+Z) puts the preset before back in one step.
root_icon_set() {
  local before
  before=$(grep "^Browser Root preset: " "$UI_LOG" | tail -1 | sed 's/^Browser Root preset: //')
  ui_mark
  ui_step "the $3 preset (Alt+$2)"         ui_key "alt+$2"
  ui_expect_new "Policy dialog preset $1" "the $3 preset's settings"
  ui_mark
  ui_step "OK (Enter)"                       ui_key Return
  ui_expect_new "Policy of Root set: $1" "Root's policy is $3"
  ui_expect_new "Browser Root preset: $1" "the Root icon shows $3"
  ui_focus_main
  ui_mark
  ui_step "undo (Ctrl+Z)"                    ui_key ctrl+z
  ui_expect_new "Browser Root preset: $before" "undone in one step: the Root icon shows $before again"
}

# ask "key" description: Quick New (Ctrl+N) and the preset question, given
# the keyboard; the key answers it (Escape cancels).
ask() {
  ui_mark
  ui_step "Quick New (Ctrl+N)"               ui_key ctrl+n
  ui_focus_dialog '^New Design$'
  echo "ok   Quick New asks the preset"
  ui_step "$2"                               ui_key "$1"
}

# expect_root_alone description: after a new design, its Browser rows logged
# (the Root icon's place among them) without Component1:1.
expect_root_alone() {
  ui_expect_new "Browser preset icon Root at " "the new design's rows are shown"
  ui_sync
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Browser Root/Component1:1 at "; then
    ui_fail "$1: the new design has Component1:1"
  fi
  echo "ok   $1"
}

# named_in_project preset: a design Quick New makes in the project, named in
# the Projects panel: the name it proposes taken with Enter; its file opens.
# Sets NAMED (Design1).
named_in_project() {
  local line
  ui_expect_new "Projects panel: naming a new design in Shop: " "the panel proposes a name" 20
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Projects panel: naming a new design in Shop: " | tail -1)
  NAMED=${line##*: }
  ui_focus_main
  ui_step "take the name $NAMED (Enter)"     ui_key Return
  ui_expect_new "New Design: made $SHOP/$NAMED.mitcad in " "$NAMED.mitcad is made" 30
  [ -f "$SHOP/$NAMED.mitcad" ] || ui_fail "$NAMED.mitcad is not in the project"
  expect_root_preset "$1" "the new design's Root icon shows $1"
}

# open_browser: File › Open from Project… through the command search, which
# starts in the current project's top.
open_browser() {
  ui_mark
  ui_step "open from project (search)"      ui_command "Open from Project"
  ui_expect_new "Project browser starts at Shop" "it starts in the project" 20
  ui_focus_dialog '^Open from Project$'
}

echo "--- A project with a design of each preset and a file that is no design"
mkdir -p "$MITCAD_PROJECTS_DIR"
cli project init "$SHOP" --author "$AUTHOR"
# A block of the root's own: Hybrid, which can take Component, not Assembly.
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 60, "height": 5, "operation": "new_body"}}]' > "$WORK/plate.json"
# Two components placed in the root: Hybrid, which cannot take Component.
printf '%s\n' '[{"cmd": "create_component", "name": "Bolt", "activate": false},' \
  ' {"cmd": "create_component", "name": "Nut", "activate": false}]' > "$WORK/frame.json"
printf '%s\n' '[{"cmd": "set_policy", "preset": "assembly"}]' > "$WORK/housing.json"
printf '%s\n' '[{"cmd": "set_policy", "preset": "part"}]' > "$WORK/bracket.json"
for design in plate frame housing bracket; do
  cli run "$WORK/$design.json" --save "$SHOP/$design.mitcad"
  cli version save "$SHOP/$design.mitcad" -m "Add $design" --author "$AUTHOR"
done
printf 'not a design\n' > "$SHOP/damaged.mitcad"
echo "ok   the project is made"

# The Projects panel shown at the start, as for a user who turned it on
# (mitcad#1020: hidden until then).
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

ui_start_display

echo "--- 1. Floating, untitled: the question, Hybrid and Component, the Root icon"
ui_start_app --chrome=floating --no-native-dialogs
ui_expect_log "Browser Root preset: hybrid" "the untitled design's Root icon shows Hybrid" 20
ask Escape "cancel the question (Esc)"
ui_expect_new "New Design preset: canceled" "canceled"
ui_focus_main
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^New Design: "; then
  ui_fail "a design was made after the question was canceled"
fi
echo "ok   nothing made"
ask alt+h "Hybrid (Alt+H)"
ui_expect_new "New Design preset: hybrid (asked)" "Hybrid chosen"
ui_expect_new "New Design: no project, an untitled design" "an untitled design"
ui_focus_main
expect_root_preset hybrid "the Root icon shows Hybrid"
# Its Component1:1, placed in Root, is what Component would not take.
root_icon "part, drawing" "Component and Drawing Only are unavailable with Component1:1 placed in Root"
root_icon_closed
ask alt+c "Component (Alt+C)"
ui_expect_new "New Design preset: part (asked)" "Component chosen"
ui_expect_new "New Design: no project, an untitled design" "an untitled design"
ui_focus_main
ui_expect_new "Browser Root preset: part" "the Root icon shows Component" 20
expect_root_alone "the Component design is the root alone"
root_icon none "every preset fits the empty Root"
root_icon_set hybrid h Hybrid
ui_stop_app

echo "--- 2. Floating, in the project: the lists, the Root icon, a design made"
ui_start_app --chrome=floating --no-native-dialogs --open "$SHOP/plate.mitcad"
UI_MARK=0 # a new log
ui_expect_log "Opened $SHOP/plate.mitcad" "plate is open" 20
ui_focus_main
expect_presets "Projects presets: " "the Projects panel shows each design's preset" \
  "Shop/plate.mitcad hybrid" "Shop/frame.mitcad hybrid" "Shop/housing.mitcad assembly" \
  "Shop/bracket.mitcad part" "Shop/damaged.mitcad unread"
ui_expect_log "Browser Root preset: hybrid" "plate's Root icon shows Hybrid"
root_icon "assembly, drawing" "Assembly and Drawing Only are unavailable with a block of Root's own"
root_icon_set part n Component
open_browser
expect_presets "Project browser presets: " "Open from Project shows each design's preset" \
  "plate hybrid" "frame hybrid" "housing assembly" "bracket part" "damaged unread"
ui_mark
ui_step "the search (Alt+S)"               ui_key alt+s
ui_type_text "frame"
ui_expect_new "Project browser search \"frame\" in all projects: 1 found: Shop/frame.mitcad" "frame found"
ui_step "back to the search (Alt+S)"       ui_key alt+s
ui_mark
ui_step "open it (Enter)"                  ui_key Return
ui_expect_new "Project browser Open from Project: chose $SHOP/frame.mitcad" "chosen"
ui_focus_main
ui_expect_new "Opened $SHOP/frame.mitcad" "frame is open" 20
ui_expect_new "Browser preset icon Root at " "frame's rows are shown"
root_icon "part, drawing" "Component and Drawing Only are unavailable with two components placed in Root"
root_icon_closed
ask alt+a "Assembly (Alt+A)"
ui_expect_new "New Design preset: assembly (asked)" "Assembly chosen"
ui_expect_new "New Design: in $SHOP" "a design of the project"
named_in_project assembly
ASSEMBLY=$NAMED
expect_presets "Projects presets: " "its row shows Assembly" "Shop/$ASSEMBLY.mitcad assembly"
ui_stop_app

echo "--- 3. Docked, in the project: the lists, Remember my choice and Component"
ui_start_app --no-native-dialogs --open "$SHOP/plate.mitcad"
UI_MARK=0 # a new log
ui_expect_log "Opened $SHOP/plate.mitcad" "plate is open" 20
ui_focus_main
expect_presets "Projects presets: " "the Projects dock shows each design's preset" \
  "Shop/plate.mitcad hybrid" "Shop/frame.mitcad hybrid" "Shop/housing.mitcad assembly" \
  "Shop/bracket.mitcad part" "Shop/damaged.mitcad unread" "Shop/$ASSEMBLY.mitcad assembly"
ui_expect_log "Browser Root preset: hybrid" "plate's Root icon shows Hybrid"
root_icon "assembly, drawing" "Assembly and Drawing Only are unavailable with a block of Root's own"
root_icon_closed
expect_root_preset hybrid "plate is still Hybrid"
open_browser
expect_presets "Project browser presets: " "Open from Project shows each design's preset" \
  "plate hybrid" "frame hybrid" "housing assembly" "bracket part" "damaged unread" "$ASSEMBLY assembly"
ui_mark
ui_step "cancel (Escape)"                  ui_key Escape
ui_expect_new "Project browser Open from Project: cancelled" "Open from Project closed"
ui_focus_main
ask alt+r "Remember my choice (Alt+R)"
ui_step "Component (Alt+C)"                ui_key alt+c
ui_expect_new "New Design preset: part (asked, remembered)" "Component chosen and remembered"
named_in_project part
COMPONENT=$NAMED
expect_root_alone "the Component design is the root alone"
root_icon none "every preset fits the empty Root"
root_icon_closed
expect_presets "Projects presets: " "its row shows Component" "Shop/$COMPONENT.mitcad part"
ui_mark
ui_step "Quick New again (Ctrl+N)"         ui_key ctrl+n
ui_expect_new "New Design preset: part (remembered)" "the remembered preset, without the question"
[ -z "$(xdotool search --onlyvisible --name '^New Design$' 2> /dev/null)" ] ||
  ui_fail "the question showed although Component was remembered"
named_in_project part
expect_presets "Projects presets: " "its row shows Component" "Shop/$NAMED.mitcad part"
ui_stop_app

ui_finish "UI design preset test"
