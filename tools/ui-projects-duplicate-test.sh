#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/MainWindowVersions.cpp app/files/RemoteController.cpp
# check-all sources: app/files/MainWindowDesignCopy.cpp core/model/src/document/link_copies.rs
# check-all sources: core/model/src/file core/model-leaves/src/file core/model/src/document/link_updates.rs core/vcs core/ffi/src/vcs.rs tools/cli
# Duplicate Design… of the Projects panel (mitcad#6254, cloud report #2375)
# through the real UI: an assembly with a linked component in a project
# whose remote is a bare repository in a folder (no network), and a second,
# Local project that is not open. Checked with the system's git and
# mitcad-cli's links query:
#   1. The design row's menu has Duplicate Design… after Rename. The picker
#      proposes the design's folder and "assembly 2"; Cancel writes nothing.
#   2. A name that is there already is not accepted. Another folder and a
#      name: the copy is written, a version of its own, sent to the remote,
#      selected in the panel and not opened; it links the same component.
#   3. Into the other project (mitcad#6383), asked once about the linked
#      designs outside it: Cancel writes nothing; Keep Saved Bodies, the
#      component keeps its body and the notice is a warning in the message
#      band, with Show hints in the message band off; Copy into the Project
#      and Link, a design linked through another one comes along too, all in
#      one version, every link followed there and the originals unchanged.
#   4. Another Folder…: a folder without a project, asked the same; the
#      button is Copy into the Parts Folder and Link (mitcad#6509).
#   5. The copy opened from the panel: its link is followed. Version
#      History's Save Copy As into another folder keeps the link too, and
#      into the other project it asks the same.
#   6. The Docked layout: the menu entry, the picker and the copy; the one
#      part of ui-projects-duplicate-docked, and only there.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-projects-duplicate-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
# Open replaces the design, so the panel stays with one window.
ui_open_in_current_window

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-projects-duplicate.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export HOME=$WORK/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
AUTHOR="Ada Tester <ada@example.invalid>"
# The projects folder: the picker lists its projects.
export MITCAD_PROJECTS_DIR=$WORK/projects
SHOP=$MITCAD_PROJECTS_DIR/Shop
YARD=$MITCAD_PROJECTS_DIR/Yard
REMOTE=$WORK/remotes/shop.git
PART=$SHOP/parts/bracket.mitcad

cli() {
  "$CLI" "$@" >> "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $*"; }
}

# expect_subjects repository path expected description: the subjects of the
# versions of a file, newest first.
expect_subjects() {
  local actual
  actual=$(git -C "$1" log --format=%s main -- "$2" 2>&1)
  [ "$actual" = "$3" ] || ui_fail "$4: the versions of $2 are '$actual', expected '$3'"
  echo "ok   $4"
}

# expect_link design path file description [check]: the design's one link as
# saved, and the file it is followed to, unchanged since the design took its
# bodies ("-": not followed); the component's body, or what the script
# `check` expects.
expect_link() {
  cli run "${5:-$WORK/check.json}" --open "$1" --keep-links --query "$WORK/links-query.json" "$WORK/links.json"
  python3 -I - "$WORK/links.json" "$2" "$3" << 'EOF' || ui_fail "$4"
import json
import os
import sys

links = json.load(open(sys.argv[1], encoding="utf-8"))["links"]
found = [(link["path"], os.path.normpath(link["file"]) if link["file"] else "-") for link in links]
if found != [(sys.argv[2], sys.argv[3])]:
    sys.exit(f"the links are {found}, expected {sys.argv[2]} followed to {sys.argv[3]}")
if any(link["changed"] for link in links):
    sys.exit("the linked file is not the one the bodies are from")
EOF
  echo "ok   $4"
}

# duplicate name proposed: Duplicate Design… of a design of Shop, up to its
# picker.
duplicate() {
  ui_mark
  ui_step "right-click $1"               ui_click_logged "Projects row Shop/$1.mitcad" 3
  ui_step "duplicate design"             ui_menu_choose "Duplicate Design..."
  ui_expect_new "Project picker target $REMOTE/$2.mitcad: free" "the picker" 20
  ui_focus_dialog '^Duplicate Design$'
}

# into_yard name: the project Yard chosen in the picker, and accepted.
into_yard() {
  ui_step "the project Yard"             ui_click_logged "Project picker row Yard"
  ui_expect_new "Project picker target Yard/$1.mitcad: free" "a place in Yard"
  ui_step "accept (Enter)"               ui_key Return
}

# expect_asked title designs: the question about the linked designs outside.
expect_asked() {
  ui_expect_new "$1 outside the project: $2 (project); choices Copy into the Project and Link | Keep Saved Bodies | Cancel; icon question" \
    "a question about the linked designs" 20
  ui_focus_dialog "^$1\$"
}

echo "--- The projects: Shop with an assembly that links parts/bracket, and a rig that links"
echo "    parts/arm, which links the bracket; and Yard"
mkdir -p "$SHOP/parts" "$SHOP/variants" "$YARD" "$WORK/remotes"
git init -q --bare "$REMOTE"
cat > "$WORK/block.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 10, "width": 20, "height": 5, "operation": "new_body"}}
]
EOF
printf '[{"cmd": "insert_component", "path": "parts/bracket.mitcad"}]\n' > "$WORK/assembly.json"
printf '[{"cmd": "insert_component", "path": "parts/arm.mitcad"}]\n' > "$WORK/rig.json"
cat > "$WORK/arm.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [50, 0],
    "length": 10, "width": 10, "height": 5, "operation": "new_body"}},
  {"cmd": "insert_component", "path": "bracket.mitcad"}
]
EOF
printf '[{"expect": {"bodies": 1, "world_volume": 1000}}]\n' > "$WORK/check.json"
printf '[{"expect": {"world_volume": 1500}}]\n' > "$WORK/check-rig.json"
printf '{"query": "links"}\n' > "$WORK/links-query.json"
cli run "$WORK/block.json" --save "$PART"
(cd "$SHOP" && cli run "$WORK/assembly.json" --save "$SHOP/assembly.mitcad") || exit 1
(cd "$SHOP/parts" && cli run "$WORK/arm.json" --save "$SHOP/parts/arm.mitcad") || exit 1
(cd "$SHOP" && cli run "$WORK/rig.json" --save "$SHOP/rig.mitcad") || exit 1
cli run "$WORK/block.json" --save "$YARD/gate.mitcad"
cli project create "$SHOP" --author "$AUTHOR" --url "$REMOTE"
cli project create "$YARD" --author "$AUTHOR"
expect_link "$SHOP/assembly.mitcad" "parts/bracket.mitcad" "$PART" "the assembly links the bracket"
expect_link "$SHOP/rig.mitcad" "parts/arm.mitcad" "$SHOP/parts/arm.mitcad" "the rig links the arm" "$WORK/check-rig.json"
original=$(sha256sum "$SHOP/assembly.mitcad")
originals=$(sha256sum "$SHOP/assembly.mitcad" "$SHOP/rig.mitcad" "$SHOP/parts/arm.mitcad" "$PART")

# The panel shown at the start, as for a user who turned it on, and hints
# kept out of the message band.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n[view]\nmessageBandHints=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
# The Docked twin leaves parts 1 to 5 out: they start the app Floating in
# either run, so there they only repeated this test, and nothing of theirs is
# used in part 6 (mitcad#7588).
if ui_layout_pass floating; then
  ui_start_app --no-native-dialogs --chrome=floating --open "$SHOP/assembly.mitcad"
  UI_MARK=0 # a new log
  ui_expect_log "Opened $SHOP/assembly.mitcad" "the assembly opened"
  ui_expect_log "Projects row Shop/assembly.mitcad at " "its row in the panel"
  ui_focus_main

  echo "--- 1. The menu entry; Cancel writes nothing"
  before=$(git -C "$SHOP" rev-parse HEAD)
  ui_mark
  ui_step "right-click the assembly"       ui_click_logged "Projects row Shop/assembly.mitcad" 3
  ui_expect_new "Context menu: Open | Rename | Duplicate Design... | Move to Project... | Delete | Version History... |" "after Rename"
  ui_step "duplicate design"               ui_menu_choose "Duplicate Design..."
  ui_expect_new "Project picker target $REMOTE/assembly 2.mitcad: free" "its own folder, the free name proposed" 20
  ui_focus_dialog '^Duplicate Design$'
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_focus_main
  ui_expect_new "Duplicate Design cancelled" "cancelled"
  [ "$(git -C "$SHOP" rev-parse HEAD)" = "$before" ] || ui_fail "Cancel recorded a version"
  [ -z "$(git -C "$SHOP" status --porcelain)" ] || ui_fail "Cancel changed the project's files"
  echo "ok   nothing written"

  echo "--- 2. Into another folder of the project"
  ui_mark
  ui_step "right-click the assembly"       ui_click_logged "Projects row Shop/assembly.mitcad" 3
  ui_step "duplicate design"               ui_menu_choose "Duplicate Design..."
  ui_expect_new "Project picker target $REMOTE/assembly 2.mitcad: free" "the picker" 20
  ui_focus_dialog '^Duplicate Design$'
  ui_step "a name that is there"           ui_type_text "assembly"
  ui_expect_new "Project picker target $REMOTE/assembly.mitcad: exists" "the clash shown in the picker"
  ui_step "Enter does not take it"         ui_key Return
  ui_step "the folder variants"            ui_click_logged "Project picker row $REMOTE/variants/"
  ui_expect_new "Project picker target $REMOTE/variants/assembly.mitcad: free" "the picker still open, free there"
  ui_step "the name field"                 ui_click_logged "Project picker name"
  ui_step "another name"                   ui_type_text "wide"
  ui_expect_new "Project picker target $REMOTE/variants/wide.mitcad: free" "the name typed"
  ui_step "duplicate (Enter)"              ui_key Return
  ui_focus_main
  COPY=$SHOP/variants/wide.mitcad
  ui_expect_new "Projects panel: duplicate $SHOP/assembly.mitcad to $COPY" "the copy's place" 20
  ui_expect_new "Projects panel: duplicated $SHOP/assembly.mitcad as $COPY" "written" 20
  ui_expect_new "Version recorded: wide.mitcad " "recorded" 20
  ui_expect_new "Projects panel selected Shop/variants/wide.mitcad" "its row selected" 20
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c "^Opened " > /dev/null; then
    ui_fail "Duplicate Design opened a design"
  fi
  echo "ok   the copy is not opened"
  [ "$(sha256sum "$SHOP/assembly.mitcad")" = "$original" ] || ui_fail "the original changed"
  expect_subjects "$SHOP" variants/wide.mitcad "Add variants/wide.mitcad: a copy of assembly.mitcad" "one version of its own"
  ui_expect_new "Remote push: sent " "sent to the remote" 30
  expect_subjects "$REMOTE" variants/wide.mitcad "Add variants/wide.mitcad: a copy of assembly.mitcad" "the remote has it"
  expect_link "$COPY" "../parts/bracket.mitcad" "$PART" "the copy links the same bracket"

  echo "--- 3. Into another project: asked about the linked designs"
  yard=$(git -C "$YARD" rev-parse HEAD)
  duplicate assembly "assembly 2"
  into_yard "assembly 2"
  expect_asked "Duplicate Design" "1 designs: bracket.mitcad"
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_focus_main
  ui_expect_new "Duplicate Design cancelled" "cancelled"
  [ "$(git -C "$YARD" rev-parse HEAD)" = "$yard" ] || ui_fail "Cancel recorded a version"
  [ -z "$(git -C "$YARD" status --porcelain)" ] || ui_fail "Cancel wrote files into Yard"
  echo "ok   nothing written"

  duplicate assembly "assembly 2"
  into_yard "assembly 2"
  expect_asked "Duplicate Design" "1 designs: bracket.mitcad"
  ui_step "keep the saved bodies (Alt+S)"  ui_key alt+s
  ui_focus_main
  ui_expect_new "Projects panel: duplicated $SHOP/assembly.mitcad as $YARD/assembly 2.mitcad" "written" 20
  ui_expect_new "Version recorded: assembly 2.mitcad " "recorded" 20
  ui_expect_new "Copied design: 1 linked component(s) not followed" "the user is told of the link"
  ui_expect_new "Message band full: warning Saved assembly 2.mitcad as version 1 " "as a warning, with hints off"
  expect_subjects "$YARD" "assembly 2.mitcad" "Add assembly 2.mitcad: a copy of assembly.mitcad" "one version in Yard"
  expect_link "$YARD/assembly 2.mitcad" "$PART" "-" "the component keeps its body and names the bracket's file"
  [ ! -e "$YARD/parts" ] || ui_fail "Keep Saved Bodies copied a linked design"

  duplicate rig "rig 2"
  into_yard "rig 2"
  expect_asked "Duplicate Design" "2 designs: arm.mitcad, bracket.mitcad"
  ui_step "copy and link (Enter)"          ui_key Return
  ui_focus_main
  ui_expect_new "Projects panel: duplicated $SHOP/rig.mitcad as $YARD/rig 2.mitcad" "written" 20
  ui_expect_new "Version recorded: rig 2.mitcad " "recorded" 20
  ui_expect_new "Copied design: 2 linked design(s) copied along: arm.mitcad, bracket.mitcad" "the linked designs came along"
  for file in "rig 2.mitcad" parts/arm.mitcad parts/bracket.mitcad; do
    expect_subjects "$YARD" "$file" "Add rig 2.mitcad: a copy of rig.mitcad" "$file in the copy's version"
  done
  [ -z "$(git -C "$YARD" status --porcelain)" ] || ui_fail "a file of the copy is in no version"
  expect_link "$YARD/rig 2.mitcad" "parts/arm.mitcad" "$YARD/parts/arm.mitcad" "the copy links the copied arm" \
    "$WORK/check-rig.json"
  expect_link "$YARD/parts/arm.mitcad" "bracket.mitcad" "$YARD/parts/bracket.mitcad" \
    "the copied arm links the copied bracket" "$WORK/check-rig.json"
  [ "$(sha256sum "$SHOP/assembly.mitcad" "$SHOP/rig.mitcad" "$SHOP/parts/arm.mitcad" "$PART")" = "$originals" ] ||
    ui_fail "an original changed"
  echo "ok   the originals are unchanged"

  echo "--- 4. Another Folder…"
  LOOSE=$WORK/loose
  mkdir -p "$LOOSE"
  duplicate assembly "assembly 2"
  ui_step "another folder (Alt+A)"         ui_key alt+a
  ui_expect_new "Project picker Duplicate Design: another folder" "the file dialog instead"
  ui_step "a folder without a project"     ui_type_path "Duplicate Design" "$LOOSE/taken along.mitcad"
  ui_expect_new "Duplicate Design outside the project: 1 designs: bracket.mitcad (folder); choices Copy into the Parts Folder and Link | Keep Saved Bodies | Cancel; icon question" \
    "asked there too, the button names the parts folder" 20
  ui_focus_dialog '^Duplicate Design$'
  ui_step "copy and link (Enter)"          ui_key Return
  ui_focus_main
  ui_expect_new "Projects panel: duplicated $SHOP/assembly.mitcad as $LOOSE/taken along.mitcad" "written" 20
  ui_expect_new "Copied design: 1 linked design(s) copied along: bracket.mitcad" "with the bracket"
  expect_link "$LOOSE/taken along.mitcad" "parts/bracket.mitcad" "$LOOSE/parts/bracket.mitcad" \
    "the copy links the bracket beside it"

  echo "--- 5. The copy opened; Version History's Save Copy As into another folder and project"
  ui_double_click_expect "Projects row Shop/variants/wide.mitcad" "Opened $COPY" "the copy opens from the panel"
  ui_focus_main
  # Both messages of a link that does not lead to its design end in the second
  # text: "link is not followed ..." and "<name>: cannot read <path> (...)", the
  # latter for a path still written from the original's folder.
  for text in "link is not followed" "it keeps the bodies saved with"; do
    if grep -cF "$text" "$UI_LOG" > /dev/null; then
      ui_fail "opening the copy: $(grep -F "$text" "$UI_LOG" | tail -1)"
    fi
  done
  echo "ok   its linked component is found"
  ui_mark
  ui_step "version history (Ctrl+Shift+H)" ui_key ctrl+shift+h
  ui_expect_new "Version History: 1 version" "the copy's own history: one version" 20
  ui_focus_dialog '^Version History - wide.mitcad$'
  ui_step "save a copy (Alt+C)"            ui_key alt+c
  ui_expect_new "Project picker target $REMOTE/variants/wide v1.mitcad: free" "the picker" 20
  ui_focus_dialog '^Save a Copy in a Project$'
  ui_step "the project's top"              ui_click_logged "Project picker row $REMOTE"
  ui_expect_new "Project picker target $REMOTE/wide v1.mitcad: free" "another folder"
  ui_step "save (Enter)"                   ui_key Return
  ui_expect_new "Version recorded: wide v1.mitcad " "recorded" 20
  expect_link "$SHOP/wide v1.mitcad" "parts/bracket.mitcad" "$PART" "Save Copy As keeps the link"
  yard=$(git -C "$YARD" rev-parse HEAD)
  for answer in Escape Return; do
    ui_focus_dialog '^Version History - wide.mitcad$'
    ui_mark
    ui_step "save a copy (Alt+C)"          ui_key alt+c
    ui_expect_new "Project picker target $REMOTE/variants/wide v1.mitcad: free" "the picker" 20
    ui_focus_dialog '^Save a Copy in a Project$'
    into_yard "wide v1"
    expect_asked "Save Copy As" "1 designs: bracket.mitcad"
    ui_step "answer with $answer"          ui_key "$answer"
    if [ "$answer" = Escape ]; then
      ui_expect_new "Save Copy As cancelled" "cancelled"
      [ "$(git -C "$YARD" rev-parse HEAD)" = "$yard" ] || ui_fail "Cancel recorded a version"
      [ -z "$(git -C "$YARD" status --porcelain)" ] || ui_fail "Cancel wrote files into Yard"
      echo "ok   nothing written"
    fi
  done
  ui_expect_new "Version recorded: wide v1.mitcad " "recorded" 20
  # Yard has a parts/bracket.mitcad since step 3: it is not written over.
  ui_expect_new "Copied design: 1 linked design(s) copied along: bracket_2.mitcad" "the bracket came along"
  expect_link "$YARD/wide v1.mitcad" "parts/bracket_2.mitcad" "$YARD/parts/bracket_2.mitcad" \
    "Save Copy As into another project links the copied bracket"
  [ -z "$(git -C "$YARD" status --porcelain)" ] || ui_fail "a file of the copy is in no version"
  [ "$(sha256sum "$PART")" = "$(grep -F "$PART" <<< "$originals")" ] || ui_fail "the bracket changed"
  ui_stop_app
fi

if ui_layout_part docked; then
  echo "--- 6. The Docked layout"
  ui_start_app --no-native-dialogs --chrome=docked --open "$SHOP/assembly.mitcad"
  UI_MARK=0 # a new log
  ui_expect_log "Opened $SHOP/assembly.mitcad" "the assembly opened in Docked"
  ui_expect_log "Projects row Shop/assembly.mitcad at " "its row in the docked panel"
  ui_focus_main
  duplicate assembly "assembly 2"
  ui_step "duplicate (Enter)"              ui_key Return
  ui_focus_main
  ui_expect_new "Projects panel: duplicated $SHOP/assembly.mitcad as $SHOP/assembly 2.mitcad" "written" 20
  ui_expect_new "Version recorded: assembly 2.mitcad " "recorded" 20
  ui_expect_new "Projects panel selected Shop/assembly 2.mitcad" "its row selected" 20
  expect_link "$SHOP/assembly 2.mitcad" "parts/bracket.mitcad" "$PART" "the copy links the bracket"
fi

ui_finish "UI projects duplicate test"
