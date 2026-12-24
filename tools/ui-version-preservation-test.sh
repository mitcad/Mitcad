#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects app/framework/QuickAccessGroup.cpp
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs tools/cli
# Unrecorded changes are never written over (mitcad#114), through the real UI
# on copies of one project made with mitcad-cli and git, checked with the
# system's git. A part of tools/ui-version-test.sh until mitcad#6064:
#   When the version that keeps bytes about to be written over cannot
#      be recorded (HEAD detached, the index locked; mitcad#114): Save as
#      New Version of a change made outside, Restore over such a change
#      and Save and Restore of unsaved changes stop with an error saying
#      why, the file's bytes and HEAD as they were (Save and Restore: the
#      changes saved, without a version); with the version recorded,
#      Restore writes over the file; a status that cannot be read stops
#      Save.
#
# No test uses the user's identity: git's global configuration is the test's
# own (GIT_CONFIG_GLOBAL, GIT_CONFIG_NOSYSTEM), and HOME is the test's, so
# the projects' default folder (Documents/Mitcad) is too.
# Runs headless on Xvfb (see ui-test-lib.sh, ui-version-lib.sh); Qt's own
# file dialogs (--no-native-dialogs), so paths can be typed into them.
# Usage: tools/ui-version-preservation-test.sh

source "$(dirname "$0")/ui-version-lib.sh"

ORIGINAL_PROJECT=$DOCUMENTS/bracket
make_versions "$ORIGINAL_PROJECT" 20 33 36 20
ui_start_display

echo "--- Failed preservation stops Save and Restore (mitcad#114)"
# Each case has a copy of the project: v1 has d3=20, v2 33, v3 36, v4 20.
# These exercise the actual UI overwrite paths, with both skipped commits
# and errors acquiring the index lock, without a fake commit implementation.
for failure in detached index-lock; do
  for operation in save restore save-and-restore; do
    PROJECT=$WORK/preservation-$failure-$operation
    cp -a "$ORIGINAL_PROJECT" "$PROJECT"
    FILE=$PROJECT/plate.mitcad
    head_before=$(in_git "$PROJECT" rev-parse HEAD)
    if [ "$operation" = restore ]; then
      ui_start_app --open "$FILE" --no-native-dialogs
    else
      ui_start_app --open "$FILE" --set d3=36 --no-native-dialogs
    fi
    ui_expect_log "Opened $FILE" "preservation scenario opened"
    if [ "$operation" != save-and-restore ]; then
      file_d3 "$FILE" 40 # unrecorded bytes about to be overwritten
      bytes_before=$(sha256sum "$FILE")
    fi
    if [ "$failure" = detached ]; then
      in_git "$PROJECT" checkout --detach
      why="The version of plate.mitcad was not recorded: HEAD is detached"
      saved_why="Saved plate.mitcad, but the version was not recorded: HEAD is detached"
    else
      : > "$PROJECT/.git/index.lock"
      why="The version of plate.mitcad could not be recorded: cannot lock the index"
      saved_why="Saved plate.mitcad, but the version could not be recorded: cannot lock the index"
    fi
    ui_mark
    if [ "$operation" = save ]; then
      ui_key ctrl+s
      ui_expect_new "Save conflict: $FILE changed outside MitCad" "external change found"
      ui_focus_dialog '^MitCad$'
      ui_key n
      ui_focus_main
      ui_expect_new "Could not preserve the external changes of plate.mitcad. Save canceled. $why" \
        "Save refused failed preservation, saying why" 20
    else
      ui_key ctrl+shift+h
      ui_expect_new "Version History selected v4" "latest design version selected"
      ui_focus_dialog '^Version History - plate.mitcad$'
      ui_key Down # v3 has d3=36, distinct from the external d3=40
      if [ "$operation" = save-and-restore ]; then
        ui_key Down # v2 has d3=33, distinct from the unsaved d3=36
      fi
      ui_key alt+r
      ui_focus_dialog '^Restore Version$'
      ui_key Return
      ui_focus_main
      if [ "$operation" = restore ]; then
        ui_expect_new "Could not preserve the external changes of plate.mitcad. Restore canceled. $why" \
          "Restore refused failed preservation, saying why" 20
      else
        # The unsaved design is written to the file (its bytes before are
        # the latest version's), but no version holds it: the restore,
        # which would write over it, stops with an error saying why.
        ui_expect_new "$saved_why" "the changes saved, without a version" 20
        ui_expect_new "Restore canceled: your changes are saved in plate.mitcad, but not as a version. $why" \
          "Save-and-Restore stops when saving a version fails, saying why" 20
        [ "$(file_d3 "$FILE")" = "[36.0]" ] || ui_fail "unsaved design was replaced by restore"
        echo "ok   the file keeps the design as saved"
      fi
      no_new_since "Version restored:" "no restore performed"
      no_new_since "Opened $FILE" "open design was not replaced"
    fi
    if [ "$operation" != save-and-restore ]; then
      [ "$(sha256sum "$FILE")" = "$bytes_before" ] || ui_fail "external bytes overwritten by $operation"
    fi
    [ "$(in_git "$PROJECT" rev-parse HEAD)" = "$head_before" ] || ui_fail "failed preservation moved HEAD"
    echo "ok   $failure blocks $operation without losing bytes"
    ui_stop_app
    rm -f "$PROJECT/.git/index.lock"
  done
done

echo "--- Restore preserves an external version successfully"
PROJECT=$WORK/preservation-successful-restore
cp -a "$ORIGINAL_PROJECT" "$PROJECT"
FILE=$PROJECT/plate.mitcad
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Opened $FILE" "successful preservation scenario opened"
file_d3 "$FILE" 40
ui_mark
ui_key ctrl+shift+h
ui_expect_new "Version History selected v4" "latest version selected"
ui_focus_dialog '^Version History - plate.mitcad$'
ui_key Down
ui_key alt+r
ui_focus_dialog '^Restore Version$'
ui_key Return
ui_focus_main
ui_expect_new "Version restored: plate.mitcad v3" "Restore succeeds after preserving external bytes"
ui_expect_new "Opened $FILE" "restored file opened"
[ "$(file_d3 "$FILE")" = "[36.0]" ] || ui_fail "requested version was not restored"
[ "$(in_git "$PROJECT" show HEAD~1:plate.mitcad | python3 -c 'import json, sys; print([p["value"] for p in json.load(sys.stdin)["parameters"] if p["name"] == "d3"])')" = "[40.0]" ] ||
  ui_fail "external bytes missing from the preserved version"
echo "ok   Restore retains external bytes in history before overwriting"
ui_stop_app

echo "--- Save fails closed when status cannot read HEAD"
PROJECT=$WORK/preservation-status-error
cp -a "$ORIGINAL_PROJECT" "$PROJECT"
FILE=$PROJECT/plate.mitcad
ui_start_app --open "$FILE" --set d3=36 --no-native-dialogs
ui_expect_log "Opened $FILE" "status-error scenario opened"
file_d3 "$FILE" 40
bytes_before=$(sha256sum "$FILE")
cp "$PROJECT/.git/HEAD" "$WORK/status-head"
# Opening the repo and reading identity still work; resolving HEAD for the
# status request fails because this well-formed reference has no object.
printf '0000000000000000000000000000000000000001\n' > "$PROJECT/.git/HEAD"
ui_mark
ui_key ctrl+s
ui_expect_new "Could not check plate.mitcad before saving:" "status failure cancels Save"
[ "$(sha256sum "$FILE")" = "$bytes_before" ] || ui_fail "status failure overwrote external bytes"
no_new_since "Save conflict: new version" "no overwrite was permitted"
cp "$WORK/status-head" "$PROJECT/.git/HEAD"
ui_stop_app

ui_finish "UI version test: failed preservation"
