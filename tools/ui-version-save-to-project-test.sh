#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/framework/QuickAccessGroup.cpp
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs tools/cli
# Files outside projects saved into one, and the author of versions asked for
# when git has none, through the real UI, checked with the system's git. A
# part of tools/ui-version-test.sh until mitcad#6064:
#   1. Save to Project of a file outside projects (saved there through
#      the project picker's Another Folder..., mitcad#176): its folder made
#      a project; another one saved into a new project (its file stays).
#   2. Without git's user.name and user.email: an older project without
#      versions opened asks for the author; cancelled, nothing is added to
#      its folder (its design opens without versions); given, Preferences
#      keep it as the default author and the project shows on the Start
#      page (mitcad#5750). New Project asks for the author in its own
#      fields.
#
# No test uses the user's identity: git's global configuration is the test's
# own (GIT_CONFIG_GLOBAL, GIT_CONFIG_NOSYSTEM), and HOME is the test's, so
# the projects' default folder (Documents/Mitcad) is too.
# Runs headless on Xvfb (see ui-test-lib.sh, ui-version-lib.sh); Qt's own
# file dialogs (--no-native-dialogs), so paths can be typed into them.
# Usage: tools/ui-version-save-to-project-test.sh

source "$(dirname "$0")/ui-version-lib.sh"

# A project's design open first: its Save As offers the project.
make_versions "$DOCUMENTS/bracket" 20
ui_start_display
ui_start_app --open "$DOCUMENTS/bracket/plate.mitcad" --no-native-dialogs
UI_MARK=0 # a new log
ui_expect_log "Opened $DOCUMENTS/bracket/plate.mitcad" "opened"
ui_focus_main

echo "--- Save to Project of a file outside projects: its folder"
SINGLE=$WORK/single
mkdir -p "$SINGLE"
ui_mark
save_as_elsewhere "$SINGLE/part.mitcad"
ui_expect_new "Saved $SINGLE/part.mitcad" "saved"
ui_expect_new "Version status: none" "no version history there"
ui_expect_new "Project indicator: not in a project" "the indicator says so"
no_new_since "Version recorded" "and no version"
ui_mark
ui_step "save to project (search)"       ui_command "Save to Project"
ui_expect_new "Project picker Save to Project: a place, reading the projects" "the project picker"
ui_focus_dialog '^Save to Project$'
ui_step "a new project (Alt+P)"          ui_key alt+p
ui_expect_new "Project picker Save to Project: new project" "New Project... chosen in the picker"
ui_expect_new "New Project dialog: $SINGLE" "the design's own folder offered"
ui_focus_dialog '^Save to Project$'
ui_expect_new "New Project dialog: folder $SINGLE: designs" "a folder of designs"
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "New Project: created $SINGLE: version " "the folder is a project"
ui_expect_new "Recorded $SINGLE/part.mitcad in the project $SINGLE" "the design recorded"
ui_focus_main
first=$(in_git "$SINGLE" log --reverse --format='%s|%an' | head -1)
[ "$first" = "Create project single|Git Test" ] || ui_fail "the folder's first version is '$first'"
echo "ok   the folder's first version"
expect_git "$SINGLE" "ls-files -- part.mitcad" "part.mitcad" "the design is in it"
expect_clean "$SINGLE" "git status is clean"

echo "--- Save to Project: into a new project, the file it came from stays"
OTHER=$WORK/other
mkdir -p "$OTHER"
ui_mark
save_as_elsewhere "$OTHER/gear.mitcad"
ui_expect_new "Saved $OTHER/gear.mitcad" "saved"
ui_mark
ui_step "save to project (search)"       ui_command "Save to Project"
ui_expect_new "Project picker Save to Project: a place, reading the projects" "the project picker"
ui_focus_dialog '^Save to Project$'
ui_step "a new project (Alt+P)"          ui_key alt+p
ui_expect_new "Project picker Save to Project: new project" "New Project... chosen in the picker"
ui_focus_dialog '^Save to Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "a new one, named after it"      type_text "$DOCUMENTS/gear"
ui_expect_new "New Project dialog: folder $DOCUMENTS/gear: missing" "a new folder"
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "Save to Project: $DOCUMENTS/gear/gear.mitcad saved in $DOCUMENTS/gear" "saved in the new project"
ui_focus_main
[ -e "$OTHER/gear.mitcad" ] || ui_fail "the file it came from is gone"
echo "ok   the file it came from stays"
expect_git "$DOCUMENTS/gear" "log --format=%s" "Save gear.mitcad
Create project gear" "the new project's versions"
expect_clean "$DOCUMENTS/gear" "git status is clean"
ui_key ctrl+q # exit
expect_exit "exited"

echo "--- Without git's user: an older project asks for the author; cancelled, nothing is added"
: > "$GIT_CONFIG_GLOBAL"
export XDG_CONFIG_HOME=$WORK/config
SETTINGS=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
KEEP=$WORK/keep
"$CLI" project init "$KEEP" --no-history > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli project init"; }
cp "$SINGLE/part.mitcad" "$KEEP/part.mitcad"
ui_start_app --no-native-dialogs
# open_project folder: Open Project of a folder typed into the folder dialog
# (the project picker's Another Folder..., mitcad#176).
open_project() {
  ui_mark
  ui_step "open project (search)"        ui_command "Open Project"
  ui_expect_new "Project picker Open a Project: a project, reading the projects" "the project picker"
  ui_focus_dialog '^Open a Project$'
  ui_step "another folder (Alt+A)"       ui_key alt+a
  ui_expect_new "Project picker Open a Project: another folder" "the folder dialog instead"
  ui_focus_dialog '^Open Project$'
  type_text "$1"
  ui_key Return
}
open_project "$KEEP"
ui_expect_new "Open Project: $KEEP: project" "an older project without versions"
ui_expect_new "Version author dialog: git has none" "the author is asked"
ui_focus_dialog '^Version Author$'
ui_step "cancel (Esc)"                   ui_key Escape
ui_focus_main
ui_expect_new "Version author dialog cancelled" "cancelled"
[ ! -e "$KEEP/.git" ] || ui_fail "a repository was made"
echo "ok   no repository in its folder"
ui_expect_new "Opened $KEEP/part.mitcad" "its design opened without versions"

echo "--- Without git's user: given once, kept as Preferences' default author"
open_project "$KEEP"
ui_expect_new "Version author dialog: git has none" "the author is asked"
ui_focus_dialog '^Version Author$'
ui_step "type the name"                  type_text "Asked Author"
ui_step "the email (Tab)"                ui_key Tab
ui_step "type the email"                 type_text "asked@example.invalid"
ui_step "OK (Enter)"                     ui_key Return
ui_focus_main
ui_expect_new "Version history started in $KEEP: version " "its history started"
# A Local project now: Open Project shows its designs on the Start page,
# none opened (mitcad#5750).
ui_expect_new "Open Project: $KEEP shown on the Start page, no design opened" "a Local project, on the Start page"
expect_git "$KEEP" "log --format=%an|%ae" "Asked Author|asked@example.invalid" "by the author given"
grep -q '^name=Asked Author' "$SETTINGS" && grep -q '^email=asked@example.invalid' "$SETTINGS" ||
  ui_fail "the author is not in the settings"
echo "ok   kept in the settings"
ui_mark
ui_step "new project (search)"           ui_command "New Project"
# New Project opens the Start page's add card (mitcad#2336); its More
# Options... is the dialog.
ui_expect_new "Start page add card more at" "the add card of Projects"
ui_step "more options"                   ui_click_logged "Start page add card more"
ui_expect_new "New Project dialog: $DOCUMENTS/Project1" "Project1 is free"
ui_focus_dialog '^New Project$'
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "New project $DOCUMENTS/Project1" "a new project, its author the default one"
ui_expect_new "Open Project: no designs in $DOCUMENTS/Project1" "an empty project (mitcad#145)"
ui_focus_main
expect_git "$DOCUMENTS/Project1" "log --format=%s|%an|%ae" "Create project Project1|Asked Author|asked@example.invalid" \
  "by Preferences' author"
ui_key ctrl+q # exit
expect_exit "exited"

ui_finish "UI version test: Save to Project"
