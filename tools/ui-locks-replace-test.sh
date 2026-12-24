#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs core/ffi/src/live.rs tools/cli
# A Cloud project's edit locks (mitcad#89) while a sync conflict waits: the
# open design replaced or saved elsewhere,
# with Mitcad on a clone of one bare repository in a folder
# (no network), checked with the system's git. The lock clock runs faster
# (MITCAD_LOCK_TIME_SCALE), so nothing waits for fixed times. A part of
# tools/ui-locks-test.sh until mitcad#6064:
#   1. With the project known to have diverged (Check for Newer Versions,
#      mitcad#1916), Resolve Sync refuses replacing a design during
#      exchange-file Open, New Design (named in the Projects panel) and
#      Close. Its geometry,
#      revision, filename and recovery data stay; allowing the next Open
#      imports into a new untitled design.
#   2. Save As during a sync conflict keeps refreshing the original lock
#      after Resolve Sync is canceled, then releases it and takes the saved
#      file's lock once a subsequent sync succeeds. Saving back to the
#      original name cancels the pending transfer before a later sync.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh, ui-locks-lib.sh); Qt's own file dialogs
# (--no-native-dialogs).
# Usage: tools/ui-locks-replace-test.sh

source "$(dirname "$0")/ui-locks-lib.sh"

ui_start_display

echo "--- 1. Resolve Sync cancels document replacement (mitcad#131)"
REPLACE=$WORK/replace.git
make_project "$REPLACE" 60 60
CA=$WORK/ada/replace
CB=$WORK/sam/replace
clone "$REPLACE" "$CA" "Ada Tester" ada@example.invalid
cp "$SOURCE" "$CA/other.mitcad"
in_git "$CA" add other.mitcad
in_git "$CA" commit -qm "Add the other design"
in_git "$CA" push -q origin main || ui_fail "publish the other design"
clone "$REPLACE" "$CB" "Sam Other" sam@example.invalid
mkdir -p "$CA/.mitcad/local"
printf '{"send_at_once": false}\n' > "$CA/.mitcad/local/sync.json"
# This case uses a separate recovery folder and an unsaved change, so the
# metadata includes its revision and original filename while the lock is held.
export MITCAD_AUTOSAVE_DIR=$WORK/replacement-autosave
export MITCAD_TEST_AUTOSAVE_SECONDS=1
start ada 1 "$CA/part.mitcad" --set d3=27
ui_expect_new "Edit lock taken: part.mitcad" "the original design holds its lock" 20
ui_expect_new "Autosaved part.mitcad:" "its unsaved geometry has recovery data" 20
python3 - "$MITCAD_AUTOSAVE_DIR" "$CA/part.mitcad" << 'EOF'
import glob, json, os, sys

folder, path = sys.argv[1:]
metadata = glob.glob(os.path.join(folder, '*.json'))
assert len(metadata) == 1, metadata
meta = json.load(open(metadata[0]))
assert meta['path'] == path and meta['document'] == 'part.mitcad', meta
assert meta['revision'] > 0, meta
doc = json.load(open(os.path.join(folder, meta['project'])))
assert next(p for p in doc['parameters'] if p['name'] == 'd3')['value'] == 27, doc['parameters']
assert len(doc['features']) == 6, doc['features']
EOF
[ "$?" = 0 ] || ui_fail "the original design's recovery state is incomplete"
cp -a "$MITCAD_AUTOSAVE_DIR" "$WORK/replacement-before"
cp "$CA/part.mitcad" "$WORK/replacement-file-before.mitcad"
ui_step "export the exchange file"       ui_command "Export"
ui_step "the STEP filename"              ui_type_path "Export" "$WORK/exchange.step"
ui_focus_main
ui_expect_new "Exported $WORK/exchange.step: step, 1 body" "a valid exchange file"

# Diverge in a different design: the original remains editable and its
# held lock remains valid, but sending the project now needs resolution.
for folder in "$CA" "$CB"; do
  python3 - "$folder/other.mitcad" "$folder" "$CA" << 'EOF'
import json, sys

path, folder, local = sys.argv[1:]
doc = json.load(open(path))
next(p for p in doc['parameters'] if p['name'] == 'd3')['value'] = 31 if folder == local else 32
with open(path, 'w') as f:
    f.write(json.dumps(doc, indent=2) + '\n')
EOF
  in_git "$folder" add other.mitcad
  in_git "$folder" commit -qm "Change the other design" || ui_fail "record a divergent version"
done
in_git "$CB" push -q origin main || ui_fail "push the other user's version"
# MitCad learns of the remote's newer version first (a check, as the
# periodic one does): with versions to send beside it, a replacement waits
# for the sync and asks before the lock goes. A divergence only the
# replacement's own background sync finds keeps the lock without asking
# (mitcad#1895, #1916).
ui_mark
ui_step "check for newer versions"       ui_command "Check for Newer Versions"
ui_expect_new "Remote check: ahead 1, behind 1" "MitCad knows the project diverged" 30

for action in Open New Close; do
  ui_mark
  case "$action" in
    Open) ui_step "open the exchange file" ui_key ctrl+o ;;
    New)
      # New Design (Ctrl+N, mitcad#175) in the project: the name typed in
      # the Projects panel, then the open design would be replaced.
      ui_step "new design (Ctrl+N)"      ui_key ctrl+n
      ui_expect_new "Projects panel: naming a new design in " "New Design names one in the panel" 20
      ui_step "type its name"            xdotool type --delay 40 "fresh"
      ui_step "take it (Enter)"          ui_key Return ;;
    Close) ui_step "close the design"      ui_key ctrl+w ;;
  esac
  ui_focus_dialog '^MitCad$'
  ui_step "don't save"                    ui_key alt+d
  if [ "$action" = Open ]; then
    ui_step "the exchange filename"       ui_type_path "Open" "$WORK/exchange.step"
  fi
  ui_expect_new "needs a choice before the release: asked" "$action reaches the real closing refusal" 30
  ui_focus_dialog '^Edit Lock$'
  ui_step "resolve sync"                  ui_key alt+r
  ui_expect_new "Edit lock: Resolve Sync" "$action refuses replacement"
  # The scheduled Sync asks to save the still-modified original design.
  # Cancel it so no subsequent sync can obscure the replacement result.
  ui_focus_dialog '^Sync$'
  ui_step "cancel the scheduled sync"     ui_key Escape
  ui_focus_main
  ui_expect_new "Sync cancelled" "the original design stays for inspection"
  # Wait through an autosave tick (every second here): an unintended
  # import would change its revision and publish a new snapshot, even if
  # the filename survived.
  sleep 1.5
  ui_sync
  title=$(ui_window_title)
  [ "$title" = 'part.mitcad* - MitCad' ] || ui_fail "$action changed the design's name: $title"
  tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    grep -qE 'Imported exchange.step|New document|New Design: made|Document closed|Autosave removed' &&
    ui_fail "$action continued after refused replacement"
  diff -r "$WORK/replacement-before" "$MITCAD_AUTOSAVE_DIR" > "$WORK/replacement.diff" ||
    { cat "$WORK/replacement.diff"; ui_fail "$action changed recovery metadata, revision or geometry"; }
  cmp -s "$WORK/replacement-file-before.mitcad" "$CA/part.mitcad" || ui_fail "$action changed the saved design"
  expect_holder "$REPLACE" ada@example.invalid "$action keeps the original edit lock"
done

ui_mark
ui_step "open again"                     ui_key ctrl+o
ui_focus_dialog '^MitCad$'
ui_step "don't save"                     ui_key alt+d
ui_step "the exchange filename"          ui_type_path "Open" "$WORK/exchange.step"
ui_expect_new "needs a choice before the release: asked" "closing asks again" 30
ui_focus_dialog '^Edit Lock$'
ui_step "release without sending"        ui_key alt+w
ui_focus_main
ui_expect_new "Imported exchange.step as" "successful Open imports into the new design" 30
ui_expect_new "Autosaved exchange:" "the untitled import has recovery data" 20
title=$(ui_window_title)
[ "$title" = 'exchange* - MitCad' ] || ui_fail "the imported design's name is $title"
python3 - "$MITCAD_AUTOSAVE_DIR" << 'EOF'
import glob, json, os, sys

folder = sys.argv[1]
metadata = glob.glob(os.path.join(folder, '*.json'))
assert len(metadata) == 1, metadata
meta = json.load(open(metadata[0]))
assert meta['path'] == '' and meta['document'] == 'exchange', meta
doc = json.load(open(os.path.join(folder, meta['project'])))
assert [feature['type'] for feature in doc['features']] == ['base'], doc['features']
EOF
[ "$?" = 0 ] || ui_fail "successful Open did not create a separate untitled import"
cmp -s "$WORK/replacement-file-before.mitcad" "$CA/part.mitcad" || ui_fail "successful Open changed the original file"
ui_stop_app
unset MITCAD_AUTOSAVE_DIR MITCAD_TEST_AUTOSAVE_SECONDS

echo "--- 2. Save As retains or reverses its pending lock transfer (mitcad#614)"
for save_as_case in transfer reverse; do
SAVEAS=$WORK/save-as-$save_as_case.git
make_project "$SAVEAS" 5 60
SA=$WORK/ada/save-as-$save_as_case
SB=$WORK/sam/save-as-$save_as_case
clone "$SAVEAS" "$SA" "Ada Tester" ada@example.invalid
cp "$SOURCE" "$SA/other.mitcad"
in_git "$SA" add other.mitcad
in_git "$SA" commit -qm "Add another design"
in_git "$SA" push -q origin main || ui_fail "publish another design"
clone "$SAVEAS" "$SB" "Sam Other" sam@example.invalid
mkdir -p "$SA/.mitcad/local"
printf '{"send_at_once": false}\n' > "$SA/.mitcad/local/sync.json"
start ada 60 "$SA/part.mitcad" --set d3=27
ui_expect_new "Edit lock taken: part.mitcad" "Save As starts with the original lock" 20
for folder in "$SA" "$SB"; do
  python3 - "$folder/other.mitcad" "$folder" "$SA" << 'EOF'
import json, sys
path, folder, local = sys.argv[1:]
doc = json.load(open(path))
next(p for p in doc['parameters'] if p['name'] == 'd3')['value'] = 31 if folder == local else 32
with open(path, 'w') as f:
    f.write(json.dumps(doc, indent=2) + '\n')
EOF
  in_git "$folder" add other.mitcad
  in_git "$folder" commit -qm "Change another design" || ui_fail "record another divergent version"
done
in_git "$SB" push -q origin main || ui_fail "publish another user's version"
# As in 1: Save As asks only when MitCad knows of the divergence.
ui_mark
ui_step "check for newer versions" ui_command "Check for Newer Versions"
ui_expect_new "Remote check: ahead 1, behind 1" "MitCad knows the project diverged" 30
ui_mark
ui_step "save under another name" ui_key ctrl+shift+s
# Save As's places (mitcad#2628): a design of a project starts at A
# project; Continue (Enter) shows the project picker.
ui_expect_new "Save As dialog place: projects" "Save As starts at A project" 20
ui_focus_dialog '^Save As$'
ui_step "a project (Enter)"             ui_key Return
ui_focus_dialog '^Save in a Project$'
ui_step "the saved name" ui_type_text "saved"
ui_expect_new "/saved.mitcad: free" "the new name is free"
ui_step "save the new file" ui_key Return
ui_expect_new "Saved $SA/saved.mitcad" "Save As wrote the new file" 20
ui_expect_new "needs a choice before the release: asked" "the original lock needs sync resolution" 30
ui_focus_dialog '^Edit Lock$'
ui_step "resolve before releasing" ui_key alt+r
ui_expect_new "Edit lock: keeping part.mitcad until sync completes for Save As saved.mitcad" \
  "the original lock controller was retained" 20
ui_focus_dialog '^Resolve Sync Conflicts$'
ui_step "cancel the resolution" ui_key Escape
ui_focus_main
ui_expect_new "Resolve Sync Conflicts cancelled" "resolution remains pending"
expect_holder "$SAVEAS" ada@example.invalid "the original lock stays owned"
# The kept lock's idle time (5 s here) passes here, in both cases: its own
# sync finds the conflict and the lock stays marked idle. Without this wait
# it can pass later, after Save As back to the original, and its sync then
# runs as Ctrl+Alt+Y below is pressed, which opens no Resolve dialog
# (mitcad#833).
ui_expect_new "Edit lock idle: part.mitcad kept, marked idle (sync: conflict)" \
  "the original lock's timer still runs" 30
ui_expect_new "Edit lock refreshed: part.mitcad (idle)" "the original lock is still refreshed" 20
[ "$(lock_refs "$SAVEAS")" = 1 ] || ui_fail "Save As abandoned or duplicated its original lock"

if [ "$save_as_case" = reverse ]; then
  ui_mark
  ui_step "save back to the original name" ui_key ctrl+shift+s
  # Save As's places (mitcad#2628): a design of a project starts at A
  # project; Continue (Enter) shows the project picker.
  ui_expect_new "Save As dialog place: projects" "Save As starts at A project" 20
  ui_focus_dialog '^Save As$'
  ui_step "a project (Enter)"             ui_key Return
  ui_focus_dialog '^Save in a Project$'
  # The original file already exists: the ordinary file dialog permits
  # the explicit overwrite that the project picker's new-name field refuses.
  # Qt's own file dialog asks first in a box titled like itself.
  ui_step "choose an existing file" ui_key alt+a
  ui_step "the original filename" ui_type_path "Save As" "$SA/part.mitcad"
  ui_focus_replace "Save As"
  ui_step "overwrite the original" ui_key alt+y
  ui_focus_main
  ui_expect_new "Saved $SA/part.mitcad" "Save As returned to the original file" 20
  ui_expect_new "Edit lock: Save As returned to part.mitcad, cancelling pending transfer to saved.mitcad" \
    "the obsolete transfer was cancelled" 20
  expect_holder "$SAVEAS" ada@example.invalid "the original lock survives the reversal"
  # Save As is a command: it made the lock active again and restarted its
  # idle time (5 s), which passes while its dialogs are typed in and fires
  # within a second of the last one closing (a modal dialog only defers
  # it). Its sync finds the same conflict; pressed while that sync runs,
  # Ctrl+Alt+Y below only says "A sync is running." and opens no Resolve
  # dialog (mitcad#833). Wait for it, as after the first Save As.
  ui_expect_new "Edit lock idle: part.mitcad kept, marked idle (sync: conflict)" \
    "the lock's idle sync after Save As back has run" 30
fi

# After Save As back the app closes the replace question and the file
# dialog and saves, and the keyboard is given back to the main window
# while it does: the key waits until that window is the active one
# (mitcad#2206).
ui_key_ready
ui_mark
ui_step "resolve the pending sync" ui_key ctrl+alt+y
ui_expect_new "Sync asked" "the key reached Sync" 20
ui_focus_dialog '^Resolve Sync Conflicts$'
ui_mark # Only the resolution's outcome, not the preceding conflict result.
ui_step "keep both versions with the default" ui_key Return
ui_focus_main
if [ "$save_as_case" = transfer ]; then
  ui_expect_new "Edit lock: sync complete, finishing Save As saved.mitcad" "the pending transfer resumes" 30
  ui_expect_new "Edit lock released: part.mitcad" "the original lock is released" 20
  ui_expect_new "Edit lock taken: saved.mitcad" "the saved file gets its lock" 20
  expected_lock=saved.mitcad
else
  ui_expect_new "Sync: " "the sync completed after reversing Save As" 30
  ui_wait_idle
  ui_sync
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE \
    'finishing Save As saved.mitcad|Edit lock released: part.mitcad|Edit lock taken: saved.mitcad' &&
    ui_fail "sync revived the cancelled Save As lock transfer"
  expected_lock=part.mitcad
fi
[ "$(lock_refs "$SAVEAS")" = 1 ] || ui_fail "the transfer left an extra lock"
ref=$(git --git-dir="$SAVEAS" for-each-ref --format='%(refname)' refs/mitcad/locks/ | head -1)
git --git-dir="$SAVEAS" show "$ref:lock.json" |
  python3 -c 'import json, sys; assert json.load(sys.stdin)["path"] == sys.argv[1]' "$expected_lock" ||
  ui_fail "the remaining lock does not belong to the saved design"
quit ada
done

ui_finish "UI locks test: replacing and Save As during a sync conflict"
