#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/framework/QuickAccessGroup.cpp
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs
# Saving versions (P12d) through the real UI, checked with the system's git:
#   1. Save to Project of an untitled design: New Project (the folder
#      typed, the author git's settings give), its name typed in the
#      project picker (mitcad#174); the first version has the undo steps'
#      names as its message, git's author and Mitcad's trailers, and git
#      status is clean. Without a change Save is disabled (mitcad#1090)
#      and Ctrl+S records no version; what is isolated, which is the
#      user's own (.mitcad/local), is saved without a version.
#   2. Autosave writes the changed design to the recovery folder but
#      records no version and leaves the file. Save with Description
#      (Ctrl+Alt+S, mitcad#175) records one with the description typed.
#   3. Opened again with a change, Ctrl+S records it without asking. A
#      change made to the file by another program: Compare shows it, Save
#      as New Version records it first and then the design on top. A newer
#      version committed with git: Cancel writes nothing, Save as New
#      Version builds on it.
#   4. Project Settings, the author: versions by the name and email there
#      (the project's repository's) instead of git's.
#   5. A file renamed outside MitCad: opened, what is isolated in it
#      follows, and Save records the rename as a version of its own, then the change.
#   6. Version History (P12e; each Save above kept a preview): the renamed
#      file's ten versions newest first with what each changed, the latest
#      with its preview compared with the one before; an older one compared
#      with the open design (a change not saved) and with the geometry;
#      Save Copy As in the project picker (mitcad#176: a version of its
#      own; the name taken then) and outside the project (Another
#      Folder...); Restore with the unsaved change saved first: git's log
#      has the restore as a new version, the file is the old version's,
#      and Save asks nothing after it; Open of an older version as an
#      untitled design, which Save As keeps in its project (the picker).
#   7. Hide Origins of a component (mitcad#7679): Save records a version
#      whose description names it, and a clone of the project, which has no
#      .mitcad/local, opens with them hidden.
# Save to Project of files outside projects and the author asked for are in
# tools/ui-version-save-to-project-test.sh, versions that cannot be recorded
# in tools/ui-version-preservation-test.sh (mitcad#6064).
#
# No test uses the user's identity: git's global configuration is the test's
# own (GIT_CONFIG_GLOBAL, GIT_CONFIG_NOSYSTEM), and HOME is the test's, so
# the projects' default folder (Documents/Mitcad) is too.
# Runs headless on Xvfb (see ui-test-lib.sh, ui-version-lib.sh); Qt's own
# file dialogs (--no-native-dialogs), so paths can be typed into them.
# Usage: tools/ui-version-test.sh

source "$(dirname "$0")/ui-version-lib.sh"

export MITCAD_TEST_AUTOSAVE_SECONDS=1
PROJECT=$DOCUMENTS/bracket
FILE=$PROJECT/block.mitcad

ui_start_display

echo "--- Save to Project of an untitled design: a new project"
ui_start_app --demo --no-native-dialogs
ui_step "fit (F6)"                       ui_key F6
ui_step "fillet (F)"                     ui_key f
ui_step "pick a face of the body"        ui_view_click 50 50
ui_step "confirm (Enter)"                ui_key Return
ui_expect_log "Added fillet on 4 edge(s)" "a fillet: a change to save"
ui_mark
ui_step "save to project (search)"       ui_command "Save to Project"
ui_expect_new "Project picker Save to Project: a place, reading the projects" "the project picker (mitcad#503)"
ui_expect_new "Project picker Save to Project: 0 projects: " "no project known yet"
ui_focus_dialog '^Save to Project$'
ui_step "a new project (Alt+P)"          ui_key alt+p
ui_expect_new "Project picker Save to Project: new project" "New Project... chosen in the picker"
ui_expect_new "New Project dialog: $DOCUMENTS/Untitled" "a new project, by default in Documents/Mitcad"
ui_focus_dialog '^Save to Project$'
ui_step "the folder (Alt+F)"             ui_key alt+f
ui_step "name it bracket"                type_text "$PROJECT"
ui_expect_new "New Project dialog: folder $PROJECT: missing" "a new folder"
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "New Project: created $PROJECT: version " "the project is made"
# Its name and folder in the project picker (mitcad#174), no file dialog.
ui_expect_new "Project picker Save in a Project: 1 projects: bracket (local)" "the project picker, the new project in it" 20
ui_focus_dialog '^Save in a Project$'
ui_expect_new "Project picker target bracket/Untitled.mitcad: free" "the design's name offered in the project's top"
ui_step "a name in the project's folder" type_text block
ui_expect_new "Project picker target bracket/block.mitcad: free" "the name typed"
ui_step "save (Enter)"                   ui_key Return
ui_expect_new "Project picker Save in a Project: chose $FILE" "chosen in the picker"
# Xvfb has no window manager: the main window gets the keyboard back.
ui_focus_main
ui_expect_new "Version author: Git Test <git-test@example.invalid> (git)" "git's author"
ui_expect_new "Saved $FILE" "saved in the project's folder"
ui_expect_new "Version recorded: block.mitcad " "a version recorded"
ui_expect_new "Version status: bracket, main, v1" "the status bar shows the version"
ui_expect_new "Version preview saved: " "with a preview of the version"
blob=$(in_git "$PROJECT" rev-parse HEAD:block.mitcad)
[ -f "$THUMBNAILS/$blob.png" ] || ui_fail "no preview $THUMBNAILS/$blob.png"
echo "ok   the preview is kept by the file's blob id, outside the project"
expect_commits "$PROJECT" 2 "two versions: the project's files and the design"
expect_git "$PROJECT" "log -1 --format=%s" "Save block.mitcad: Add Fillet1" "the message has the undo step's name"
expect_git "$PROJECT" "log -1 --format=%an|%ae|%cn" "Git Test|git-test@example.invalid|Git Test" "by git's author"
expect_git "$PROJECT" "log -1 --format=%(trailers:key=Mitcad-Format,valueonly)" "3" "with Mitcad's trailers"
expect_git "$PROJECT" "log --reverse --format=%s" "Create project bracket
Save block.mitcad: Add Fillet1" "the project's first version"
expect_git "$PROJECT" "ls-files" ".gitattributes
.gitignore
.mitcad/project.json
block.mitcad" "the versioned files"
expect_clean "$PROJECT" "git status is clean"
expect_git "$PROJECT" "config user.name" "Git Test" "the author in the project's repository"

# isolate_body: Isolate on Body1's row.
isolate_body() {
  ui_step "right-click Body1's row"      ui_click_logged "Browser Root/Bodies/Body1" 3
  ui_step "choose Isolate"               ui_menu_choose "Isolate"
}

echo "--- No change, or only Isolate: no version"
# Save is disabled while nothing changed (mitcad#1090): Ctrl+S does nothing.
ui_save_state disabled "nothing changed: Save has nothing to do"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_sync
no_new_since "Version recorded" "nothing changed: no version"
no_new_since "Version author dialog" "the author is not asked"
ui_mark
isolate_body
ui_expect_new "Isolated body " "the body isolated"
# Save keeps it (in .mitcad/local), so Save is enabled.
ui_save_state enabled "something isolated: Save has it to keep"
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Version unchanged: block.mitcad (v1)" "what is isolated is not versioned"
[ -f "$PROJECT/.mitcad/local/display/block.mitcad.json" ] || ui_fail "nothing isolated in .mitcad/local"
echo "ok   what is isolated is kept in .mitcad/local"
expect_commits "$PROJECT" 2 "still two versions"
expect_clean "$PROJECT" "git status is clean"

echo "--- Autosave records no version; Save with Description"
checksum=$(sha256sum "$FILE")
ui_mark
ui_step "undo Isolate (Ctrl+Z)"          ui_key ctrl+z
ui_step "undo the fillet (Ctrl+Z)"       ui_key ctrl+z
ui_expect_new "Autosaved block.mitcad: " "the change autosaved" 10
expect_commits "$PROJECT" 2 "autosave recorded no version"
[ "$(sha256sum "$FILE")" = "$checksum" ] || ui_fail "autosave changed the project file"
echo "ok   the project file is as saved"
expect_clean "$PROJECT" "git status is clean"
ui_mark
ui_step "save with description (Ctrl+Alt+S)" ui_key ctrl+alt+s
ui_expect_new "Save with Description dialog: Save block.mitcad: Undo Add Fillet1" \
  "the dialog offers the automatic message, without Isolate's step"
ui_focus_dialog '^Save with Description$'
ui_step "type the description's summary" xdotool type --delay 20 "No fillet"
ui_step "a new line (Enter)"             ui_key Return
ui_step "and more"                       xdotool type --delay 20 "The plate without its rounding."
ui_step "save (Ctrl+Enter)"              ui_key ctrl+Return
ui_focus_main
ui_expect_new "Version recorded: block.mitcad " "the version recorded"
ui_expect_new " v2: No fillet" "with the description's first line"
expect_git "$PROJECT" "log -1 --format=%B" "No fillet
The plate without its rounding.

Mitcad-Version: $(in_git "$PROJECT" log -1 --format=%B | sed -n 's/^Mitcad-Version: //p')
Mitcad-Format: 3" "the whole description"
expect_commits "$PROJECT" 3 "three versions"
[ ! -f "$PROJECT/.mitcad/local/display/block.mitcad.json" ] || ui_fail "something isolated is still kept"
echo "ok   nothing isolated any more: nothing kept"
ui_key ctrl+q # exit
expect_exit "exited"

echo "--- Opened with a change: Ctrl+S"
ui_start_app --open "$FILE" --set d3=30 --no-native-dialogs
ui_expect_log "Opened $FILE" "opened"
ui_expect_log "Version status: bracket, main, v2" "the status bar shows the version opened"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Version recorded: block.mitcad " "a version recorded"
no_new_since "Version author dialog" "without asking for the author"
expect_git "$PROJECT" "log -1 --format=%s" "Save block.mitcad: Change d3" "named after the change"

echo "--- A change outside MitCad: compare, then a version of it first"
file_d3 "$FILE" 40 # another program
ui_mark
ui_step "undo the change of d3 (Ctrl+Z)" ui_key ctrl+z
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Save conflict: $FILE changed outside MitCad (the file)" "Save notices the change"
ui_focus_dialog '^MitCad$'
ui_step "compare (O)"                    ui_key o
ui_expect_new "Save conflict: compare: Changes from the file in the folder to the open design:" "Compare"
ui_expect_new "d3 (Extrude1 distance): 40 mm -> 20 mm" "it shows d3"
ui_focus_dialog '^Compare block.mitcad$'
ui_step "close the comparison (Esc)"     ui_key Escape
ui_focus_dialog '^MitCad$'
ui_step "save as a new version (N)"      ui_key n
ui_focus_main
ui_expect_new "Save conflict: new version" "a new version"
ui_expect_new "Version recorded: block.mitcad " "versions recorded"
expect_git "$PROJECT" "log -2 --format=%s" "Save block.mitcad: Undo Change d3
Save block.mitcad as changed outside MitCad" "the change outside first, the design on top"
[ "$(file_d3 "$FILE")" = "[20.0]" ] || ui_fail "the file has d3 $(file_d3 "$FILE")"
[ "$(in_git "$PROJECT" show HEAD~1:block.mitcad | python3 -c 'import json, sys; print([p["value"] for p in json.load(sys.stdin)["parameters"] if p["name"] == "d3"])')" = "[40.0]" ] ||
  ui_fail "the version before has not the other program's d3"
echo "ok   both are in the history"
expect_clean "$PROJECT" "git status is clean"

echo "--- A newer version from git: cancel, then on top of it"
file_d3 "$FILE" 45
in_git "$PROJECT" -c user.name="Git Elsewhere" -c user.email=elsewhere@example.invalid commit -qam "Elsewhere"
elsewhere=$(sha256sum "$FILE")
ui_mark
ui_step "redo the change of d3 (Ctrl+Y)" ui_key ctrl+y
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Save conflict: $FILE changed outside MitCad (a newer version)" "Save notices the newer version"
ui_focus_dialog '^MitCad$'
ui_step "cancel (Esc)"                   ui_key Escape
ui_focus_main
ui_expect_new "Save conflict: cancelled" "cancelled"
[ "$(sha256sum "$FILE")" = "$elsewhere" ] || ui_fail "the file was written"
echo "ok   nothing written"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_focus_dialog '^MitCad$'
ui_step "save as a new version (N)"      ui_key n
ui_focus_main
ui_expect_new "Version recorded: block.mitcad " "recorded"
expect_git "$PROJECT" "log -2 --format=%s|%an" "Save block.mitcad: Change d3|Git Test
Elsewhere|Git Elsewhere" "on top of the newer version"
[ "$(file_d3 "$FILE")" = "[30.0]" ] || ui_fail "the file has d3 $(file_d3 "$FILE")"
echo "ok   the file has the design's d3"

echo "--- Project Settings: the project's author instead of git's"
ui_mark
ui_step "project settings (search)"      ui_command "Project Settings"
ui_expect_new "Project Settings dialog: bracket, local; " "Project Settings"
ui_focus_dialog '^Project Settings - bracket$'
ui_step "the author's name (Alt+A)"      ui_key alt+a
ui_step "type the name"                  type_text "Settings Author"
ui_step "the email (Tab)"                ui_key Tab
ui_step "type the email"                 type_text "settings@example.invalid"
ui_step "close (Esc)"                    ui_key Escape
ui_focus_main
ui_expect_new "Project Settings: author Settings Author <settings@example.invalid>" "saved"
expect_git "$PROJECT" "config user.email" "settings@example.invalid" "in the project's repository"
ui_mark
ui_step "undo the change of d3 (Ctrl+Z)" ui_key ctrl+z
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Version author: Settings Author <settings@example.invalid> (git)" "the project's author"
ui_expect_new "Version recorded: block.mitcad " "recorded"
expect_git "$PROJECT" "log -1 --format=%an|%ae" "Settings Author|settings@example.invalid" "by the settings' author"
ui_mark
isolate_body
ui_save_state enabled "something isolated: Save has it to keep"
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Version unchanged: block.mitcad" "what is isolated kept, no version"
[ -f "$PROJECT/.mitcad/local/display/block.mitcad.json" ] || ui_fail "nothing isolated in .mitcad/local"
ui_key ctrl+q # exit
expect_exit "exited"

echo "--- Renamed outside MitCad"
mv "$FILE" "$PROJECT/plate.mitcad"
FILE=$PROJECT/plate.mitcad
versions=$(commits "$PROJECT")
ui_start_app --open "$FILE" --set d3=33 --no-native-dialogs
ui_expect_log "Renamed from block.mitcad: its display state moved along" "the rename is found"
ui_expect_log "Opened $FILE" "opened"
[ -f "$PROJECT/.mitcad/local/display/plate.mitcad.json" ] && [ ! -e "$PROJECT/.mitcad/local/display/block.mitcad.json" ] ||
  ui_fail "what is isolated did not follow the file"
echo "ok   what is isolated followed the file"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Version recorded: plate.mitcad " "recorded"
expect_git "$PROJECT" "log -2 --format=%s" "Save plate.mitcad: Change d3
Rename block.mitcad to plate.mitcad" "the rename, then the change"
expect_commits "$PROJECT" $((versions + 2)) "two versions more"
expect_git "$PROJECT" "log --follow --format=%s -- plate.mitcad" "$(in_git "$PROJECT" log --format=%s | grep -v '^Create project')" \
  "git follows the rename back to the first version"
expect_clean "$PROJECT" "git status is clean"
ui_key ctrl+q # exit
expect_exit "exited"

echo "--- Version History: the versions, what each changed, comparisons"
FILE=$PROJECT/plate.mitcad
# The file's versions as git sees them (the same linear history): their
# short ids by number, v1 the oldest.
version_id() {
  local count
  count=$(in_git "$PROJECT" log --follow --format=%H -- plate.mitcad | wc -l)
  in_git "$PROJECT" log --follow --format=%H -- plate.mitcad | sed -n "$((count - $1 + 1))p" | cut -c1-7
}
count=$(in_git "$PROJECT" log --follow --format=%H -- plate.mitcad | wc -l)
[ "$count" = 10 ] || ui_fail "plate.mitcad has $count versions, expected 10"
v8=$(version_id 8)
ui_start_app --open "$FILE" --set d3=36 --no-native-dialogs
ui_expect_log "Opened $FILE" "opened, with a change not saved"
ui_mark
ui_step "version history (Ctrl+Shift+H)" ui_key ctrl+shift+h
ui_expect_new "Version History dialog: plate.mitcad, reading its versions" "the window"
ui_expect_new "Version History: 10 versions of plate.mitcad: v10 $(version_id 10) Save plate.mitcad: Change d3 | v9 $(version_id 9) Rename block.mitcad to plate.mitcad (renamed from block.mitcad) | v8 " \
  "the versions newest first, through the rename"
ui_expect_new "Version History changes: v10 d3 20 mm -> 33 mm, features modified: 1 | v9 no changes | v8 d3 30 mm -> 20 mm" \
  "what each version changed against the one before"
ui_expect_new " | v1 first version" "the first version"
ui_expect_new "Version History selected v10 ($(version_id 10)): preview" "the latest selected, with its preview"
ui_expect_new "Version History compare v10 with v9: Changes from v9 ($(version_id 9)) to v10 ($(version_id 10)):" \
  "compared with the version before"
ui_expect_new "d3 (Extrude1 distance): 20 mm -> 33 mm" "the change of d3"
ui_focus_dialog '^Version History - plate.mitcad$'
ui_mark
ui_step "two versions back (Down Down)"  ui_key Down Down
ui_expect_new "Version History selected v8 ($v8)" "v8 selected"
ui_expect_new "Version History compare v8 with v7: " "compared with v7"
ui_expect_new "d3 (Extrude1 distance): 30 mm -> 20 mm" "what v8 changed"
ui_mark
ui_step "with the open design (Alt+D)"   ui_key alt+d
ui_expect_new "Version History compare v8 with the open design: Changes from v8 ($v8) to the open design (with its unsaved changes):" \
  "compared with the open design"
ui_expect_new "d3 (Extrude1 distance): 20 mm -> 36 mm" "the unsaved change of d3"
ui_mark
ui_step "compare the geometry (Alt+G)"   ui_key alt+g
ui_expect_new "Version History geometry v8 with the open design: Summary: d3 20 mm -> 36 mm" "both computed" 30
ui_expect_new "Geometry: |   Body1: volume 48000 -> 86400 mm^3 (+38400, +80%)" "the body's volume compared, by its name"

echo "--- Version History: Save Copy As"
COPIES=$WORK/copies
mkdir -p "$COPIES"
ui_focus_dialog '^Version History - plate.mitcad$'
ui_mark
ui_step "save a copy (Alt+C)"            ui_key alt+c
ui_expect_new "Save Copy As dialog: plate v8.mitcad" "named after the version"
# In the project picker (mitcad#176): the version's project and folder,
# the name offered.
ui_expect_new "Project picker target bracket/plate v8.mitcad: free" "the project picker, the name offered" 20
ui_focus_dialog '^Save a Copy in a Project$'
ui_step "save (Enter)"                   ui_key Return
ui_expect_new "Project picker Save a Copy in a Project: chose $PROJECT/plate v8.mitcad" "chosen in the picker"
ui_expect_new "Saved a copy of plate.mitcad v8 ($v8) as $PROJECT/plate v8.mitcad" "saved in the project"
ui_expect_new "Version recorded: plate v8.mitcad " "a version of its own"
[ "$(file_d3 "$PROJECT/plate v8.mitcad")" = "[20.0]" ] || ui_fail "the copy has d3 $(file_d3 "$PROJECT/plate v8.mitcad")"
expect_commits "$PROJECT" 12 "the copy in the project is a version"
ui_focus_dialog '^Version History - plate.mitcad$'
ui_mark
ui_step "save a copy (Alt+C)"            ui_key alt+c
ui_expect_new "Project picker target bracket/plate v8.mitcad: exists" "the name is taken now" 20
ui_focus_dialog '^Save a Copy in a Project$'
ui_step "another folder (Alt+A)"         ui_key alt+a
ui_expect_new "Project picker Save a Copy in a Project: another folder" "the file dialog instead"
ui_focus_dialog '^Save Copy As$'
ui_step "a folder outside projects"      type_text "$COPIES/plate-v8.mitcad"
ui_key Return
ui_expect_new "Saved a copy of plate.mitcad v8 ($v8) as $COPIES/plate-v8.mitcad" "saved"
[ "$(file_d3 "$COPIES/plate-v8.mitcad")" = "[20.0]" ] || ui_fail "the copy has d3 $(file_d3 "$COPIES/plate-v8.mitcad")"
echo "ok   the copy is v8's design"
expect_commits "$PROJECT" 12 "a copy outside the project is no version of it"

echo "--- Version History: Restore, the unsaved change saved first"
ui_focus_dialog '^Version History - plate.mitcad$'
ui_mark
ui_step "restore (Alt+R)"                ui_key alt+r
ui_expect_new "Version History restore v8 ($v8)" "Restore chosen"
ui_expect_new "Restore dialog: v8 ($v8) of plate.mitcad (unsaved changes)" "asked, with the unsaved change"
ui_focus_dialog '^Restore Version$'
ui_step "save and restore (Enter)"       ui_key Return
ui_focus_main
ui_expect_new "Version recorded: plate.mitcad " "the unsaved change recorded first"
ui_expect_new "Version restored: plate.mitcad v8 ($v8) as v12 (" "v8 restored as a new version"
ui_expect_new "Opened $FILE" "the restored design opened"
ui_expect_new "Version status: bracket, main, v12" "the status bar shows it"
expect_git "$PROJECT" "log -2 --format=%s|%an" "Restore v8 of plate.mitcad ($v8)|Settings Author
Save plate.mitcad: Change d3|Settings Author" "the restore on top of the saved change, by the project's author"
[ "$(file_d3 "$FILE")" = "[20.0]" ] || ui_fail "the file has d3 $(file_d3 "$FILE")"
[ "$(in_git "$PROJECT" rev-parse HEAD:plate.mitcad)" = "$(in_git "$PROJECT" rev-parse "$v8:block.mitcad")" ] ||
  ui_fail "the restored file is not v8's"
echo "ok   the file is v8's again"
expect_clean "$PROJECT" "git status is clean"
ui_save_state disabled "nothing to save: the restored design is unchanged"
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_sync
no_new_since "Version recorded" "nothing to save: the restored file is no change outside MitCad"
no_new_since "Save conflict" "Save does not ask"

echo "--- Version History: Open an older version as a new design"
ui_mark
ui_step "version history (Ctrl+Shift+H)" ui_key ctrl+shift+h
ui_expect_new "Version History: 12 versions of plate.mitcad: v12 $(version_id 12) Restore v8 of plate.mitcad" "the restore listed"
ui_expect_new "Version History changes: v12 d3 36 mm -> 20 mm, features modified: 1 | v11 d3 33 mm -> 36 mm" \
  "what the restore changed"
ui_expect_new "Version History selected v12 ($(version_id 12)): preview" "the restored version has v8's preview"
ui_focus_dialog '^Version History - plate.mitcad$'
ui_mark
ui_step "the version before (Down)"      ui_key Down
ui_expect_new "Version History selected v11 ($(version_id 11))" "v11 selected"
ui_step "open (Alt+O)"                   ui_key alt+o
ui_focus_main
ui_expect_new "Opened version v11 ($(version_id 11)) of plate.mitcad as plate v11" "opened as a new design"
ui_expect_new "Version status: none" "untitled: no version history"
xdotool search --name '^plate v11 - MitCad [^ ]+$' > /dev/null || ui_fail "the window is not titled plate v11"
echo "ok   the window is titled plate v11"
ui_mark
ui_step "version history (Ctrl+Shift+H)" ui_key ctrl+shift+h
ui_expect_new "Version History: no version history for plate v11" "an untitled design has none"
ui_focus_dialog '^Version History$'
ui_step "cancel (Esc)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
# The project picker (mitcad#176): the version's project offered.
ui_expect_new "Project picker target bracket/plate v11.mitcad: free" "the project picker in the version's project" 20
ui_focus_dialog '^Save in a Project$'
ui_step "a name in the project"          type_text "plate-v11"
ui_expect_new "Project picker target bracket/plate-v11.mitcad: free" "the name typed"
ui_step "save (Enter)"                   ui_key Return
ui_focus_main
ui_expect_new "Saved $PROJECT/plate-v11.mitcad" "Save asks for a name"
ui_expect_new "Version recorded: plate-v11.mitcad " "a file of its own in the project"
[ "$(file_d3 "$PROJECT/plate-v11.mitcad")" = "[36.0]" ] || ui_fail "the file has d3 $(file_d3 "$PROJECT/plate-v11.mitcad")"
echo "ok   it is v11's design"
expect_git "$PROJECT" "log -1 --format=%s" "Save plate-v11.mitcad" "recorded"
expect_clean "$PROJECT" "git status is clean"
ui_key ctrl+q # exit
expect_exit "exited"

echo "--- What is hidden is versioned with the design"
cat > "$WORK/parts.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Part"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 20, "width": 20, "height": 10, "operation": "new_body"}},
  {"cmd": "activate_component", "component": "Root"}
]
EOF
"$CLI" run "$WORK/parts.json" --save "$PROJECT/parts.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
in_git "$PROJECT" add parts.mitcad
in_git "$PROJECT" commit -qm "Parts"
ui_start_app --open "$PROJECT/parts.mitcad" --no-native-dialogs
ui_expect_log "Opened $PROJECT/parts.mitcad" "opened"
ui_mark
ui_step "right-click Part:1's row"       ui_click_logged "Browser Root/Part:1" 3
ui_step "choose Hide Origins"            ui_menu_choose "In the View" "Hide Origins"
ui_expect_new "Hide Origins of Part" "its origins hidden"
ui_save_state enabled "a change of the design"
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Version recorded: parts.mitcad " "a version recorded"
expect_git "$PROJECT" "log -1 --format=%s" "Save parts.mitcad: Hide Origins of Part" "named after what was hidden"
expect_clean "$PROJECT" "git status is clean"
ui_key ctrl+q # exit
expect_exit "exited"
in_git "$WORK" clone -q "$PROJECT" "$WORK/clone"
[ ! -e "$WORK/clone/.mitcad/local" ] || ui_fail "the clone has the user's own state"
ui_start_app --open "$WORK/clone/parts.mitcad" --no-native-dialogs
ui_expect_log "Opened $WORK/clone/parts.mitcad" "the clone's design opened"
ui_mark
ui_step "right-click Part:1's row"       ui_click_logged "Browser Root/Part:1" 3
ui_expect_new "| Selectable | Show Origins" "the origins are hidden there too"
ui_step "close the menu (Esc)"           ui_key Escape
ui_key ctrl+q # exit
expect_exit "exited"

ui_finish "UI version test"
