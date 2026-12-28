#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs tools/cli
# Open Project, Open..., Open Recent and New Design with Local and Cloud
# projects (mitcad#89) through the real UI, on two projects made with
# mitcad-cli and git, a bare repository in a folder standing in for the cloud
# (no network). A part of tools/ui-project-test.sh until mitcad#6064.
#   Open Project (mitcad#176: the project picker lists the projects, also
#      one without versions; Another Folder... the folder dialog) of each
#      kind of folder: a Cloud project shown on the Start page with its
#      designs, none opened until its card is chosen (mitcad#5750), an
#      older one without versions (its history starts, then the page), a
#      folder inside a project (the page at that folder), a git repository
#      and a folder of designs and an empty folder (New Project with the
#      folder fixed; a project made opens the newest design, mitcad#145), a
#      project inside another git repository (no versions: opened as
#      before); a Local project chosen in the picker shows on the Start
#      page, its design chosen there (at a start with no project open,
#      which the Projects panel says, mitcad#2469); Open... and Open Recent
#      of a design in a project; New Design (Ctrl+N) there names a design in
#      the Projects panel (mitcad#175: New and New Design are one command).
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh, ui-project-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so paths can be typed into them.
# Usage: tools/ui-project-open-test.sh

source "$(dirname "$0")/ui-project-lib.sh"

make_robot_and_gear
ui_start_display

echo "--- Open Project: each kind of folder"
OLD=$WORK/old
"$CLI" project init "$OLD" --no-history > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli project init"; }
mkdir -p "$OLD/parts"
OUTER=$WORK/outer
git init -q "$OUTER"
"$CLI" project init "$OUTER/inner" --no-history > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli project init"; }
REPO=$WORK/repo
readme_remote "$WORK/parts.git"
git clone -q "$WORK/parts.git" "$REPO"
DESIGNS=$WORK/designs
mkdir -p "$DESIGNS"
cp "$ROBOT/Robot arm.mitcad" "$DESIGNS/a.mitcad"
cp "$ROBOT/Robot arm.mitcad" "$DESIGNS/b.mitcad"
EMPTY_FOLDER=$WORK/empty-folder
mkdir -p "$EMPTY_FOLDER"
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
  ui_step "type the folder"              type_path "Open Project" "$1"
  ui_expect_new "Open Project: $1: $2" "$3"
}
open_project "$GEAR" project "a Cloud project"
browsed "$GEAR"
choose_on_start "gear/gear.mitcad"
opened "$GEAR/gear.mitcad" "its design opened once chosen" 20
ui_expect_new "Remote check: ahead 0, behind 0" "its remote checked" 20
ui_expect_new "Project indicator: gear, cloud, synced" "Cloud"
open_project "$OLD" project "an older project without versions"
ui_expect_new "Version history started in $OLD: version " "its history starts"
browsed "$OLD"
ui_expect_new "Start page place: old (" "its (empty) top on the Start page" 20
ui_focus_main
open_project "$OLD/parts" inside_project "a folder inside a project"
ui_expect_new "Open Project: $OLD shown on the Start page (folder parts), no design opened" \
  "the project on the Start page, at the folder chosen" 20
ui_expect_new "Start page place: old/parts/ (" "the folder shown" 20
ui_focus_main
open_project "$OUTER/inner" project "a project inside another repository"
ui_expect_new "Project: no versions inner at $OUTER/inner (inside $OUTER)" "a project without versions"
ui_expect_new "Project indicator: inner, no versions (inside $OUTER)" "the indicator says so"
ui_focus_main
indicator_menu "Save to Project..." "its menu: Save to Project"
open_project "$EMPTY_FOLDER" empty "an empty folder"
ui_expect_new "New Project dialog: $EMPTY_FOLDER" "New Project with the folder"
ui_focus_dialog '^New Project$'
ui_expect_new "New Project dialog: folder $EMPTY_FOLDER: empty" "an empty folder"
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "Open Project: no designs in $EMPTY_FOLDER" "made an empty project" 20
ui_focus_main
open_project "$REPO" repository "a git repository"
ui_expect_new "New Project dialog: storage cloud" "Storage preset to Cloud: the repository has a remote"
ui_focus_dialog '^New Project$'
ui_expect_new "New Project dialog: folder $REPO: repository" "a repository"
ui_step "local (Alt+L)"                  ui_key alt+l
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "Open Project: no designs in $REPO" "made a project in the repository" 20
ui_focus_main
open_project "$DESIGNS" designs "a folder of designs"
ui_focus_dialog '^New Project$'
ui_expect_new "New Project dialog: folder $DESIGNS: designs" "designs"
ui_step "create (Enter)"                 ui_key Return
# No design chooser (mitcad#145): the newest design opens, the Projects
# panel lists the others.
ui_expect_new "(newest)" "several designs: the newest opens" 20
chosen=$(grep -o "Open Project: [ab]\.mitcad (newest)" "$UI_LOG" | tail -1 | sed 's/Open Project: //; s/ (newest)//')
[ -n "$chosen" ] || ui_fail "no design opened"
opened "$DESIGNS/$chosen" "the newest design opened"
ui_expect_new "Projects tree: designs (local, current): a.mitcad v1" "the Projects panel lists the designs" 20
expect_git "$DESIGNS" "ls-files" ".gitattributes
.gitignore
.mitcad/project.json
a.mitcad
b.mitcad" "the designs are in the first version"
ui_key ctrl+q
expect_exit "exited"

echo "--- Open Project: chosen in the project picker; its designs on the Start page, one chosen there"
ui_start_app --no-native-dialogs
# The projects are remembered for the picker; the panel lists the open ones
# only (mitcad#2469), none yet, and says so.
ui_expect_log "Projects panel: no project open: " "no project open at the start" 20
ui_mark
ui_step "open project (search)"          ui_command "Open Project"
ui_expect_new "Project picker Open a Project: a project, reading the projects" "the project picker (mitcad#176)"
listed=$(picker_listed "Open a Project")
designs=$(picked_project "$DESIGNS" local)
[ -n "$designs" ] || ui_fail "the folder of designs is not listed: $listed"
[ -n "$(picked_project "$GEAR" cloud)" ] || ui_fail "the Cloud project is not listed: $listed"
[ -n "$(picked_project "$OUTER/inner" "no versions")" ] || ui_fail "the project without versions is not listed: $listed"
echo "ok   the projects listed, also one without versions"
ui_focus_dialog '^Open a Project$'
ui_step "the folder of designs"          ui_click_logged "Project picker row $designs"
ui_expect_new "Project picker selected $designs" "selected"
ui_step "open (Enter)"                   ui_key Return
ui_expect_new "Project picker Open a Project: chose $DESIGNS" "chosen in the picker"
ui_expect_new "Open Project: $DESIGNS: project" "the folder of designs is a project now"
# Its designs on the Start page, the one opened last not loaded
# (mitcad#5750): a design opens once it is chosen there.
browsed "$DESIGNS"
choose_on_start "designs/$chosen"
opened "$DESIGNS/$chosen" "opened once chosen"

echo "--- Open... and Open Recent of a design in a project"
ui_mark
ui_step "open (Ctrl+O)"                  ui_key ctrl+o
ui_step "a design of a project"          type_path "Open" "$ROBOT/Robot arm.mitcad"
ui_focus_main
opened "$ROBOT/Robot arm.mitcad" "opened" 20
ui_expect_new "Project: local Robot arm at $ROBOT" "its project is the current one"
ui_expect_new "Project indicator: Robot arm, local, v1" "Local"
ui_mark
ui_step "file menu (Alt+F)"              ui_key alt+f
ui_step "open recent (R)"                ui_key r
ui_expect_new "Recent files: Robot arm.mitcad - Robot arm | " "designs listed with their projects"
ui_step "the second (2)"                 ui_key 2
opened "$DESIGNS/" "Open Recent opened the other project's design" 20
ui_expect_new "Project: local designs at $DESIGNS" "its project is the current one"

echo "--- New Design (Ctrl+N) with a current project: named in the Projects panel"
ui_mark
ui_step "new design (Ctrl+N)"            ui_key ctrl+n
ui_expect_new "New Design: in $DESIGNS" "a design of the current project, not an untitled one"
ui_expect_new "Projects panel: naming a new design in " "named in the Projects panel" 20
ui_step "cancel (Escape)"                ui_key Escape
ui_expect_new "Projects panel: new design cancelled" "cancelled: nothing made"
ui_focus_main
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "New document"; then
  ui_fail "New Design in a project opened an untitled design"
fi
ui_key ctrl+q
expect_exit "exited"

ui_finish "UI project test: Open Project"
