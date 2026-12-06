#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/VersionHistory.cpp app/files/MainWindowVersions.cpp
# check-all sources: core/vcs/src/releases.rs core/vcs/src/api.rs core/model-api/src/drawing_templates.rs
# Releases of designs (mitcad#3548) through the real UI, checked with the
# system's git. A project made with mitcad-cli holds a design with versions
# v1 and v2.
#   1. Docked: Version History shows no release; v1 (v2 the working
#      version) is marked with Mark as Release, R1 offered and taken: one
#      new version holds only the release's file, git status is clean, the
#      list shows R1 as the current release; Open of v1 opens it as a new
#      design that is release R1.
#   2. v3 recorded, the app started again: Version History still shows R1
#      at v1 as the current release; v3 marked: R2 is the current release,
#      R1 an earlier one, and the open design (v3's content) is release R2.
#   3. Floating: opened, the design (v3's content) is release R2; the same
#      releases in Version History; v1 marked again makes R1 the current
#      release under its own name, and the open design stays release R2 (a
#      release keeps describing its content).
#
# No test uses the user's identity: git's global configuration is the
# test's own (GIT_CONFIG_GLOBAL, GIT_CONFIG_NOSYSTEM), and HOME is the
# test's. Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-release-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

WORK=$(mktemp -d /tmp/mitcad-ui-release.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export HOME=$WORK/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Rel Tester\n\temail = rel@example.invalid\n' > "$GIT_CONFIG_GLOBAL"
AUTHOR="Rel Tester <rel@example.invalid>"
PROJECT=$WORK/project
FILE=$PROJECT/block.mitcad

in_git() {
  local folder=$1
  shift
  git -C "$folder" "$@"
}

expect_git() {
  local actual
  # shellcheck disable=SC2086
  actual=$(in_git "$1" $2 2>&1) || ui_fail "$4: git $2: $actual"
  [ "$actual" = "$3" ] || ui_fail "$4: git $2 gives '$actual', expected '$3'"
  echo "ok   $4"
}

expect_commits() {
  local count
  count=$(in_git "$PROJECT" rev-list --count HEAD)
  [ "$count" = "$1" ] || ui_fail "$2: $count versions in the project, expected $1"
  echo "ok   $2"
}

expect_clean() {
  local status
  status=$(in_git "$PROJECT" status --porcelain 2>&1)
  [ -z "$status" ] || ui_fail "$1: git status: $status"
  echo "ok   $1"
}

# cli arguments...: mitcad-cli, which must not fail.
cli() {
  "$CLI" "$@" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $*"; }
}

# save_height mm message: the design's height changed and recorded.
save_height() {
  printf '[{"cmd": "set_parameter", "name": "height", "value": "%s mm"}]\n' "$1" > "$WORK/height.json"
  cli run "$WORK/height.json" --open "$FILE" --save "$FILE"
  cli version save "$FILE" -m "$2" --author "$AUTHOR"
}

# version_id n: the short id of version n of block.mitcad (v1 the oldest).
version_id() {
  local count
  count=$(in_git "$PROJECT" log --format=%H -- block.mitcad | wc -l)
  in_git "$PROJECT" log --format=%H -- block.mitcad | sed -n "$((count - $1 + 1))p" | cut -c1-7
}

expect_exit() {
  for _ in $(seq 1 50); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: MitCad did not exit"
  UI_RUNNER=""
  echo "ok   $1"
}

cli project init "$PROJECT" --author "$AUTHOR"
cat > "$WORK/block.json" << 'JSON'
[
  {"cmd": "add_parameter", "name": "height", "value": "10 mm"},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}}
]
JSON
cli run "$WORK/block.json" --save "$FILE"
cli version save "$FILE" -m "First version" --author "$AUTHOR"
save_height 15 "Taller"
expect_commits 3 "the project, v1 and v2"
v1=$(version_id 1)
v2=$(version_id 2)

ui_start_display

echo "--- Docked: v1 marked as release R1 while v2 is the working version"
ui_start_app --open "$FILE"
ui_expect_log "Opened $FILE" "the design opened"
ui_mark
ui_step "version history (Ctrl+Shift+H)" ui_key ctrl+shift+h
ui_expect_new "Version History: 2 versions of block.mitcad: v2 $v2 Taller | v1 $v1 First version" "the versions"
ui_expect_new "Version History releases of block.mitcad: none" "no release yet"
ui_focus_dialog '^Version History - block.mitcad$'
ui_mark
ui_step "the first version (Down)"       ui_key Down
ui_expect_new "Version History selected v1 ($v1)" "v1 selected"
ui_step "mark as release (Alt+M)"        ui_key alt+m
ui_expect_new "Version History mark release dialog: v1 ($v1), R1 offered" "its name asked, R1 offered"
ui_focus_dialog '^Mark as Release$'
ui_step "take R1 (Enter)"                ui_key Return
ui_expect_new "Release marked: R1 of block.mitcad v1 ($v1), recorded as " "v1 marked as R1"
ui_expect_new "Version History releases of block.mitcad: R1 v1 $v1 (current)" "R1 listed as the current release"
expect_commits 4 "one version for the release"
expect_git "$PROJECT" "log -1 --format=%s|%an" "Release R1 of block.mitcad ($v1)|Rel Tester" "the release's version"
changed=$(in_git "$PROJECT" show --name-only --format= HEAD | sed '/^$/d')
case "$changed" in
.mitcad/releases/*.json) echo "ok   the release's version holds only its file" ;;
*) ui_fail "the release's version changed: $changed" ;;
esac
expect_clean "git status is clean"
expect_git "$PROJECT" "rev-list --count HEAD -- block.mitcad" "2" "the design's versions stay two"
ui_focus_dialog '^Version History - block.mitcad$'
ui_mark
ui_step "open v1 (Alt+O)"                ui_key alt+o
ui_focus_main
ui_expect_new "Opened version v1 ($v1) of block.mitcad as block v1" "v1 opened as a new design"
ui_expect_new "Opened version v1 is release R1" "the opened version is release R1"
ui_key ctrl+q # exit
expect_exit "exited"

echo "--- Started again after v3: R1 stays current; v3 marked as R2"
save_height 20 "Taller again"
v3=$(version_id 3)
ui_start_app --open "$FILE"
ui_expect_log "Opened $FILE" "the design opened"
ui_mark
ui_step "version history (Ctrl+Shift+H)" ui_key ctrl+shift+h
ui_expect_new "Version History releases of block.mitcad: R1 v1 $v1 (current)" "R1 is still the current release"
ui_focus_dialog '^Version History - block.mitcad$'
ui_expect_new "Version History selected v3 ($v3)" "the latest selected"
ui_mark
ui_step "mark as release (Alt+M)"        ui_key alt+m
ui_expect_new "Version History mark release dialog: v3 ($v3), R2 offered" "R2 offered"
ui_focus_dialog '^Mark as Release$'
ui_step "take R2 (Enter)"                ui_key Return
ui_expect_new "Release marked: R2 of block.mitcad v3 ($v3), recorded as " "v3 marked as R2"
ui_expect_new "Version release of block.mitcad: R2" "the open design, v3's content, is release R2"
ui_expect_new "Version History releases of block.mitcad: R1 v1 $v1 | R2 v3 $v3 (current)" \
  "R2 the current release, R1 an earlier one"
expect_commits 6 "v3 and R2's version"
expect_clean "git status is clean"
ui_focus_dialog '^Version History - block.mitcad$'
ui_step "close (Esc)"                    ui_key Escape
ui_focus_main
ui_key ctrl+q # exit
expect_exit "exited"

echo "--- Floating: R1 made the current release again"
ui_start_app --open "$FILE" --chrome=floating
ui_expect_log "Opened $FILE" "the design opened in the Floating layout"
ui_expect_log "Version release of block.mitcad: R2" "opened, it is release R2"
ui_mark
ui_step "version history (Ctrl+Shift+H)" ui_key ctrl+shift+h
ui_expect_new "Version History releases of block.mitcad: R1 v1 $v1 | R2 v3 $v3 (current)" "the same releases"
ui_focus_dialog '^Version History - block.mitcad$'
ui_mark
ui_step "v1 (Down Down)"                 ui_key Down Down
ui_expect_new "Version History selected v1 ($v1)" "v1 selected"
ui_step "mark as release (Alt+M)"        ui_key alt+m
ui_expect_new "Version History make current R1 (v1 ($v1))" "asked to make R1 current again"
ui_focus_dialog '^Mark as Release$'
ui_step "yes (Alt+Y)"                    ui_key alt+y
ui_expect_new "Release made current: R1 of block.mitcad v1 ($v1), recorded as " "R1 current again"
ui_expect_new "Version History releases of block.mitcad: R2 v3 $v3 | R1 v1 $v1 (current)" \
  "R1 the current release, under its own name"
# A release keeps describing its content when another becomes current.
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Version release of block.mitcad:"; then
  ui_fail "the open design's release changed: $(grep -F "Version release of" "$UI_LOG" | tail -1)"
fi
echo "ok   the open design, v3's content, is still release R2"
expect_commits 7 "one version for making it current"
expect_clean "git status is clean"
[ "$(in_git "$PROJECT" ls-files .mitcad/releases | wc -l)" = 2 ] || ui_fail "not two releases recorded"
echo "ok   two releases recorded"
ui_focus_dialog '^Version History - block.mitcad$'
ui_step "close (Esc)"                    ui_key Escape
ui_focus_main
ui_key ctrl+q # exit
expect_exit "exited"

echo "PASS: releases in Version History"
