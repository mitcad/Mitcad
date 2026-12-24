#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs tools/cli
# Local and Cloud projects (mitcad#89) through the real UI, with bare
# repositories in folders standing in for the cloud (no network), checked
# with the system's git, in one run of the application:
#   1. New Project, Local: Documents/Mitcad/Project1 offered, the folder
#      typed, the author git's; the project starts empty (mitcad#145), its
#      first design is made with File > New Design, named in the Projects
#      panel, and opens; the indicator says "Robot arm, local, v1" and its
#      menu has Version History and Project Settings.
#   2. The regression of mitcad#89: right after New Project, Project
#      Settings > Cloud > Share sends the whole history to an empty
#      repository, with no other step; the indicator is Cloud and synced,
#      and its menu has Sync Now. Change... is refused for a repository of
#      another history and takes a copy of the same repository. Cloud ->
#      Local: Stop Syncing removes the remote, nothing else.
#   3. New Project, Cloud: to an empty repository (the address typed: a
#      shared folder), and to one with a README (the project beside it, the
#      history after the README's). Open It for a folder that is a project
#      (one with two remotes and none followed: the indicator says no
#      remote is chosen, and Project Settings asks which to follow),
#      Open It Instead for a remote that holds one, Create as Local for Now
#      for a remote that cannot be reached.
# Open Project is in tools/ui-project-open-test.sh, Save to Project and
# Insert Component in tools/ui-project-save-test.sh (mitcad#6064).
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh, ui-project-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so paths can be typed into them.
# Usage: tools/ui-project-test.sh

source "$(dirname "$0")/ui-project-lib.sh"

ui_start_display

echo "--- New Project, Local"
ROBOT="$DOCUMENTS/Robot arm"
ui_start_app --no-native-dialogs
ui_expect_log "Project indicator: not in a project" "an untitled design is in no project"
indicator_menu "Save to Project..." "a loose design's menu: Save to Project"
ui_mark
ui_step "new project (search)"           ui_command "New Project"
new_project_dialog
ui_expect_new "New Project dialog: $DOCUMENTS/Project1" "Documents/Mitcad/Project1 offered"
ui_expect_new "New Project dialog: folder $DOCUMENTS/Project1: missing" "the folder looked at"
ui_focus_dialog '^New Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "type the folder"                type_text "$ROBOT"
ui_expect_new "New Project dialog: folder $ROBOT: missing" "a new folder"
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "New Project: creating $ROBOT (local)" "created as Local"
ui_expect_new "New Project: created $ROBOT: version " "made" 20
ui_expect_new "Project: local Robot arm at $ROBOT" "the current project"
ui_expect_new "New project $ROBOT" "the window has the new project"
ui_expect_new "Open Project: no designs in $ROBOT" "an empty project: no design named after it" 20
new_design "Robot arm"
opened "$ROBOT/Robot arm.mitcad" "its first design opened" 20
ui_expect_new "Project indicator: Robot arm, local, v1" "the indicator: Local, v1"
expect_git "$ROBOT" "log --format=%s|%an|%ae" "Add Robot arm.mitcad|Ada Tester|ada@example.invalid
Create project Robot arm|Ada Tester|ada@example.invalid" "two versions, by git's author"
expect_git "$ROBOT" "ls-files" ".gitattributes
.gitignore
.mitcad/project.json
Robot arm.mitcad" "the project's files and its first design"
expect_git "$ROBOT" "config user.email" "ada@example.invalid" "the author in the repository's configuration"
expect_git "$ROBOT" "remote" "" "no remote: Local"
expect_clean "$ROBOT" "git status is clean"
indicator_menu "Version History... | Project Settings..." "a Local project's menu"

echo "--- The regression: New Project, then Project Settings > Cloud > Share"
SHARE=$WORK/share.git
git init -q --bare "$SHARE"
ui_mark
ui_step "project settings (search)"      ui_command "Project Settings"
ui_expect_new "Project Settings dialog: Robot arm, local; edit locks on, idle 10 min, poll 10 s; live updates none; author Ada Tester <ada@example.invalid>" \
  "Project Settings of the Local project"
ui_focus_dialog '^Project Settings - Robot arm$'
ui_step "git (Alt+G)"                    ui_key alt+g
ui_expect_new "Project Settings: storage cloud (share)" "the Cloud section to share"
ui_expect_new "Project Settings: authors to publish: Ada Tester <ada@example.invalid>" "the authors of its versions"
ui_step "the address (Alt+E)"            ui_key alt+e
ui_step "type the repository's folder"   type_text "$SHARE"
ui_expect_new "Cloud check $SHARE: " "the address checked" 20
ui_expect_new "Reachable and empty: the project's versions go there." "an empty repository"
ui_step "share (Alt+S)"                  ui_key alt+s
ui_expect_new "Project Settings: share to $SHARE" "shared"
ui_expect_new "Project Settings: shared Robot arm to $SHARE: versions sent" "its versions sent" 30
ui_expect_new "Project: cloud Robot arm at $ROBOT (origin $SHARE)" "the project is Cloud now"
ui_expect_new "Project indicator: Robot arm, cloud, synced" "the indicator: Cloud, synced" 20
expect_sent "$ROBOT" "$SHARE" "the remote has the whole history"
[ "$(in_git "$ROBOT" rev-parse --abbrev-ref '@{upstream}')" = "origin/main" ] || ui_fail "main does not follow origin/main"
echo "ok   main follows origin/main"

echo "--- Change...: another history refused, the same repository taken"
OTHER=$WORK/other.git
readme_remote "$OTHER"
MOVED=$WORK/moved.git
git clone -q --bare "$SHARE" "$MOVED"
ui_mark
ui_step "change the address (Alt+H)"     ui_key alt+h
ui_expect_new "Change Address dialog: $SHARE" "the dialog"
ui_focus_dialog '^Change Address$'
ui_step "the address (Alt+E)"            ui_key alt+e
ui_step "another repository"             type_text "$OTHER"
ui_expect_new "Change Address refused: This repository has another history" "another history is refused" 20
ui_step "the same repository, moved"     type_text "$MOVED"
ui_expect_new "Cloud check $MOVED: " "checked" 20
ui_expect_new "The same repository: it holds the project's history." "the same history"
ui_step "change (Enter)"                 ui_key Return
ui_expect_new "Project Settings: address changed to $MOVED" "the address changed"
expect_git "$ROBOT" "remote get-url origin" "$MOVED" "origin is the new address"
ui_focus_dialog '^Project Settings - Robot arm$'
ui_step "close (Esc)"                    ui_key Escape
ui_focus_main
ui_expect_new "Project Settings closed" "closed"
# Sync Now gets the newer versions too (mitcad#2628).
indicator_menu "Sync Now | Version History... | Project Settings... | Open in Browser" \
  "a Cloud project's menu"

echo "--- Cloud -> Local: Stop Syncing"
ui_mark
ui_step "project settings (search)"      ui_command "Project Settings"
ui_expect_new "Project Settings dialog: Robot arm, cloud $MOVED" "Project Settings of the Cloud project"
ui_focus_dialog '^Project Settings - Robot arm$'
ui_step "local (Alt+L)"                  ui_key alt+l
ui_expect_new "Project Settings: stop syncing asked" "asked first"
ui_focus_dialog '^Stop Syncing$'
ui_step "stop syncing (Alt+S)"           ui_key alt+s
ui_expect_new "Project Settings: stopped syncing $ROBOT (was $MOVED)" "stopped"
ui_focus_dialog '^Project Settings - Robot arm$'
ui_step "close (Esc)"                    ui_key Escape
ui_focus_main
ui_expect_new "Project indicator: Robot arm, local, v1" "Local again"
expect_git "$ROBOT" "remote" "" "the remote removed"
[ "$(git --git-dir="$MOVED" rev-parse main)" = "$(in_git "$ROBOT" rev-parse HEAD)" ] || ui_fail "the repository lost versions"
echo "ok   the versions stay in the repository"

echo "--- New Project, Cloud: an empty repository"
EMPTY=$WORK/empty.git
git init -q --bare "$EMPTY"
GEAR=$DOCUMENTS/gear
ui_mark
ui_step "new project (search)"           ui_command "New Project"
new_project_dialog
ui_focus_dialog '^New Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "type the folder"                type_text "$GEAR"
ui_step "git (Alt+G)"                    ui_key alt+g
ui_expect_new "New Project dialog: storage cloud" "Cloud chosen"
ui_step "the address (Alt+E)"            ui_key alt+e
ui_step "type the repository's folder"   type_text "$EMPTY"
ui_expect_new "Cloud check $EMPTY: " "checked" 20
ui_expect_new "Reachable and empty: ready." "empty: ready"
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "New Project: creating $GEAR (cloud $EMPTY)" "created as Cloud"
ui_expect_new "New Project: created $GEAR: version " "made and sent" 30
ui_expect_new "Open Project: no designs in $GEAR" "an empty project" 20
new_design "gear"
opened "$GEAR/gear.mitcad" "its first design opened" 20
ui_expect_new "Project indicator: gear, cloud, synced" "the indicator: Cloud, synced" 20
expect_sent "$GEAR" "$EMPTY" "the remote has the project"
expect_clean "$GEAR" "git status is clean"

echo "--- New Project, Cloud: a repository with a README"
README_REMOTE=$WORK/readme.git
readme_remote "$README_REMOTE"
PLATE=$DOCUMENTS/plate
ui_mark
ui_step "new project (search)"           ui_command "New Project"
new_project_dialog
ui_focus_dialog '^New Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "type the folder"                type_text "$PLATE"
ui_step "git (Alt+G)"                    ui_key alt+g
ui_step "the address (Alt+E)"            ui_key alt+e
ui_step "type the repository's folder"   type_text "$README_REMOTE"
ui_expect_new "MitCad adds the project beside the repository's files (README.md)." "the README stays" 20
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "New Project: created $PLATE: version " "made beside the README" 30
ui_expect_new "Open Project: no designs in $PLATE" "no designs beside the README" 20
new_design "plate"
opened "$PLATE/plate.mitcad" "its first design opened" 20
expect_git "$PLATE" "log --reverse --format=%s" "Add a README
Create project plate
Add plate.mitcad" "the project's versions after the README's"
[ -f "$PLATE/README.md" ] || ui_fail "no README.md in the project"
echo "ok   the README is in the project's folder"
expect_sent "$PLATE" "$README_REMOTE" "the remote has the project"

echo "--- New Project: Open It for a project's folder; several remotes, none followed: Project Settings asks which"
# Two remotes added with git while another project is open.
in_git "$ROBOT" remote add first "$SHARE"
in_git "$ROBOT" remote add second "$MOVED"
ui_mark
ui_step "new project (search)"           ui_command "New Project"
new_project_dialog
ui_focus_dialog '^New Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "a project's folder"             type_text "$ROBOT"
ui_expect_new "New Project dialog: folder $ROBOT: project" "a project already"
ui_step "open it (Enter)"                ui_key Return
ui_expect_new "New Project: Open It $ROBOT" "Open It"
ui_expect_new "Open Project: $ROBOT: project" "opened as a project"
opened "$ROBOT/Robot arm.mitcad" "its design opened" 20
ui_expect_new "Project: local Robot arm at $ROBOT (remotes first, second, none followed)" "no remote followed"
ui_expect_new "Project indicator: Robot arm, cloud, no remote chosen" "the indicator: no remote chosen"
indicator_menu "Version History... | Project Settings..." "nothing to sync yet"
ui_mark
ui_step "project settings (search)"      ui_command "Project Settings"
ui_expect_new "Project Settings: several remotes, none followed: first, second" "Project Settings asks which"
ui_focus_dialog '^Project Settings - Robot arm$'
ui_step "the remote (Alt+M)"             ui_key alt+m
ui_step "the second one (Down)"          ui_key Down
ui_step "follow (Alt+W)"                 ui_key alt+w
ui_expect_new "Project Settings: following second ($MOVED), second/main" "second followed"
ui_expect_new "Project: cloud Robot arm at $ROBOT (second $MOVED)" "the project is Cloud, through second"
expect_git "$ROBOT" "config branch.main.remote" "second" "main follows second"
ui_focus_dialog '^Project Settings - Robot arm$'
ui_step "close (Esc)"                    ui_key Escape
ui_focus_main
ui_expect_new "Project indicator: Robot arm, cloud, synced" "the indicator: Cloud, synced" 20

echo "--- New Project: Open It Instead for a remote with a project"
OPENED=$DOCUMENTS/shared-gear
ui_mark
ui_step "new project (search)"           ui_command "New Project"
new_project_dialog
ui_focus_dialog '^New Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "type the folder"                type_text "$OPENED"
ui_step "git (Alt+G)"                    ui_key alt+g
ui_step "the address (Alt+E)"            ui_key alt+e
ui_step "a repository with a project"    type_text "$EMPTY"
ui_expect_new "This repository holds a MitCad project: Open It Instead opens it into the folder." "it holds a project" 20
ui_step "open it instead (Alt+I)"        ui_key alt+i
ui_expect_new "New Project: Open It Instead $EMPTY into $OPENED" "Open It Instead"
ui_expect_new "Open from Cloud dialog: " "Open from Cloud with the same address and folder"
ui_focus_dialog '^Open from Git$'
ui_expect_new "Open from Cloud dialog: clone, enabled" "ready to open it" 20
ui_step "open (Enter)"                   ui_key Return
ui_expect_new "Open from Cloud: clone $EMPTY into $OPENED" "cloned"
opened "$OPENED/gear.mitcad" "its design opened" 30
ui_expect_new "Project indicator: shared-gear, cloud" "Cloud"

echo "--- New Project: Create as Local for Now"
UNREACHABLE=https://127.0.0.1:9/nobody/nothing.git
LATER=$DOCUMENTS/later
ui_mark
ui_step "new project (search)"           ui_command "New Project"
new_project_dialog
ui_focus_dialog '^New Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "type the folder"                type_text "$LATER"
ui_step "git (Alt+G)"                    ui_key alt+g
ui_step "the address (Alt+E)"            ui_key alt+e
ui_step "a server that is not there"     type_text "$UNREACHABLE"
ui_expect_new "Cloud check $UNREACHABLE: network" "it cannot be reached" 30
ui_step "create as local for now (Alt+N)" ui_key alt+n
ui_expect_new "New Project: Create as Local for Now" "Create as Local for Now"
ui_expect_new "New Project: creating $LATER (local)" "made Local"
ui_expect_new "Project indicator: later, local" "the indicator: Local" 20
ui_focus_main
expect_git "$LATER" "remote" "" "no remote"
ui_key ctrl+q
expect_exit "exited"

ui_finish "UI project test"
