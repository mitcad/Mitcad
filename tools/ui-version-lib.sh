# SPDX-License-Identifier: MIT
# Shared by the tests of saved versions (P12d, split by mitcad#6064):
# tools/ui-version-test.sh (saving, the author, Version History),
# tools/ui-version-save-to-project-test.sh (files outside projects, no git
# user) and tools/ui-version-preservation-test.sh (versions that cannot be
# recorded). Source this file; it is not a script. It sources
# ui-test-lib.sh, gives the test a folder (WORK), a HOME and git settings of
# its own, and has their helpers.

source "$(dirname "${BASH_SOURCE[0]}")/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }

# Short names: the tests type these paths, 20 ms a letter (mitcad#6064).
WORK=$(mktemp -d /tmp/mc-ver.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export HOME=$WORK/h
mkdir -p "$HOME"
DOCUMENTS=$HOME/Documents/Mitcad
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE
printf '[user]\n\tname = Git Test\n\temail = git-test@example.invalid\n' > "$GIT_CONFIG_GLOBAL"
SETTINGS=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
# Versions' previews (P12e), in the test's application data.
THUMBNAILS=$XDG_DATA_HOME/Mitcad/Mitcad/thumbnails
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# in_git folder git-arguments...: the system's git in a project.
in_git() {
  local folder=$1
  shift
  git -C "$folder" "$@"
}

# expect_git folder "git arguments" expected description
expect_git() {
  local actual
  # shellcheck disable=SC2086
  actual=$(in_git "$1" $2 2>&1) || ui_fail "$4: git $2: $actual"
  [ "$actual" = "$3" ] || ui_fail "$4: git $2 gives '$actual', expected '$3'"
  echo "ok   $4"
}

# commits folder: the number of versions in the project.
commits() { in_git "$1" rev-list --count HEAD; }

expect_commits() {
  [ "$(commits "$1")" = "$2" ] || ui_fail "$3: $(commits "$1") versions in $1, expected $2"
  echo "ok   $3"
}

expect_clean() {
  local status
  status=$(in_git "$1" status --porcelain 2>&1)
  [ -z "$status" ] || ui_fail "$2: git status in $1: $status"
  echo "ok   $2"
}

# file_d3 project [value]: prints d3 of a project file, or sets it (as
# another program would change the file).
file_d3() {
  python3 - "$@" << 'EOF'
import json, sys

doc = json.load(open(sys.argv[1]))
values = [p for p in doc['parameters'] if p['name'] == 'd3']
if len(sys.argv) > 2:
    values[0]['value'] = float(sys.argv[2])
    if 'expression' in values[0]:
        values[0]['expression'] = '%g mm' % float(sys.argv[2])
    with open(sys.argv[1], 'w') as f:
        f.write(json.dumps(doc, indent=2) + '\n')
else:
    print([p['value'] for p in values])
EOF
}

# type_text text: replaces the text of the focused dialog's field (ui_type_text).
type_text() { ui_type_text "$1"; }

# type_path title path: the path typed into Qt's file dialog (ui_type_path), accepted.
type_path() {
  ui_type_path "$1" "$2"
  ui_focus_main
}

# save_as_elsewhere path: Save As while a project is current: the project
# picker (mitcad#176), then Another Folder... and the path typed into the
# file dialog.
save_as_elsewhere() {
  ui_step "save as (Ctrl+Shift+S)"       ui_key ctrl+shift+s
  # Save As's places (mitcad#2628): a design of a project starts at A
  # project; Continue (Enter) shows the project picker.
  ui_expect_new "Save As dialog place: projects" "Save As starts at A project" 20
  ui_focus_dialog '^Save As$'
  ui_step "a project (Enter)"             ui_key Return
  ui_expect_new "Project picker Save in a Project: a place, reading the projects" "the project picker"
  ui_focus_dialog '^Save in a Project$'
  ui_step "another folder (Alt+A)"       ui_key alt+a
  ui_expect_new "Project picker Save in a Project: another folder" "the file dialog instead"
  ui_step "outside projects"             type_path "Save As" "$1"
}

# no_new_since "text" description: nothing logged with the text since the mark.
no_new_since() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF -- "$1" && ui_fail "$2: '$1' logged"
  echo "ok   $2"
}

expect_exit() {
  for _ in $(seq 1 50); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: Mitcad did not exit"
  UI_RUNNER=""
  echo "ok   $1"
}

# make_versions project d3...: a project of plate.mitcad (a design whose d3
# is Extrude1's distance) with a version for each value of d3, made with
# mitcad-cli and git.
make_versions() {
  local project=$1 value number=0
  shift
  mkdir -p "$(dirname "$project")"
  "$CLI" project init "$project" --author "Git Test <git-test@example.invalid>" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli project init $project"; }
  cp "$UI_LIB_DIR/cli/tests/v1_boss.mitcad" "$project/plate.mitcad"
  for value in "$@"; do
    number=$((number + 1))
    file_d3 "$project/plate.mitcad" "$value"
    in_git "$project" add plate.mitcad
    in_git "$project" commit -qm "Version $number: d3 $value" || ui_fail "git commit in $project"
  done
  [ "$(in_git "$project" rev-list --count HEAD -- plate.mitcad)" = "$number" ] || ui_fail "$project has not $number versions"
  echo "ok   the project is made: plate.mitcad with $number version(s)"
}
