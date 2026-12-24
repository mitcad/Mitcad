# SPDX-License-Identifier: MIT
# Shared by the tests of Local and Cloud projects (mitcad#89, split by
# mitcad#6064): tools/ui-project-test.sh (New Project and the project's
# storage), tools/ui-project-open-test.sh (Open Project) and
# tools/ui-project-save-test.sh (Save to Project and Insert Component).
# Source this file; it is not a script. It sources ui-test-lib.sh, gives the
# test a folder (WORK), a HOME and git settings of its own, and has their
# helpers.

source "$(dirname "${BASH_SOURCE[0]}")/ui-test-lib.sh"
# New and Open replace the design, as these steps expect (mitcad#1172).
ui_open_in_current_window

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# Short names: the tests type these paths, 20 ms a letter (mitcad#6064).
WORK=$(mktemp -d /tmp/mc-pr.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export HOME=$WORK/h
mkdir -p "$HOME"
DOCUMENTS=$HOME/Documents/Mitcad
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_TEST_REMOTE_RETRY_SECONDS=2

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

expect_clean() {
  local status
  status=$(in_git "$1" status --porcelain 2>&1)
  [ -z "$status" ] || ui_fail "$2: git status in $1: $status"
  echo "ok   $2"
}

# expect_sent project remote description: the remote's main is the project's.
expect_sent() {
  local mine theirs
  mine=$(in_git "$1" rev-parse HEAD)
  theirs=$(git --git-dir="$2" rev-parse main 2> /dev/null)
  [ "$mine" = "$theirs" ] || ui_fail "$3: the remote's main is $theirs, $1 has $mine"
  echo "ok   $3"
}

# A bare repository with a README (and its own history).
readme_remote() {
  local bare=$1 seed=$WORK/seed-$RANDOM
  git init -q --bare "$bare"
  git init -q "$seed"
  echo "# Shared parts" > "$seed/README.md"
  in_git "$seed" add README.md
  in_git "$seed" -c user.name="Readme Author" -c user.email=readme@example.invalid commit -qm "Add a README"
  in_git "$seed" push -q "$bare" HEAD:main 2> /dev/null
  rm -rf "$seed"
}

type_text() { ui_type_text "$1"; }

# type_path title path: the path typed into Qt's file dialog (ui_type_path), accepted.
type_path() {
  ui_type_path "$1" "$2"
}

# picker_listed title: waits until the project picker titled so has read the
# projects since the mark ("Project picker <title>: <n> projects: ..."),
# and gives them.
picker_listed() {
  local line=""
  for _ in $(seq 1 100); do
    line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Project picker $1: [0-9]* projects: " | tail -1)
    [ -n "$line" ] && break
    sleep 0.2
  done
  echo "${line:-the project picker $1 listed no projects}"
}

# picked_project root kind: the key the project picker logs the project at
# root by (the name the Projects panel shows, or its folder when two
# listed projects have the same name).
picked_project() {
  grep "^Project picker project .*: $2, $1\$" "$UI_LOG" | tail -1 | sed 's/^Project picker project \(.*\): [a-z ]*, .*$/\1/'
}

# ctrl_click_logged "text": a Ctrl+click at the last "<text> at x,y" (more
# designs chosen in the project picker, mitcad#5090).
ctrl_click_logged() {
  local at
  at=$(ui_logged_at "$1") || ui_failed_within "$at"
  xdotool mousemove $at keydown ctrl click 1 keyup ctrl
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

# opened path description [seconds]: waits until a design opened (the
# dialog that made or opened it closed), then gives the main window the
# keyboard again (Xvfb has no window manager to do it).
opened() {
  ui_expect_new "Opened $1" "$2" "${3:-20}"
  ui_focus_main
}

# browsed root: Open Project showed the project on the Start page with its
# designs and opened none (mitcad#5750): no design opened since the mark.
browsed() {
  ui_expect_new "Open Project: $1 shown on the Start page, no design opened" "its designs on the Start page" 20
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Opened "; then
    ui_fail "Open Project opened a design: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Opened " | head -1)"
  fi
  echo "ok   no design opened by Open Project"
}

# choose_on_start key: the design's card on the Start page (its key
# "<project>/<path>") clicked once the page shows it; the design opens.
choose_on_start() {
  ui_focus_main
  ui_expect_new "Start page card $1 at " "its card on the Start page" 20
  ui_step "choose $1 on the Start page"  ui_click_logged "Start page card $1"
}

# expect_title title: the main window's title (the design shown).
expect_title() {
  local title=""
  for _ in $(seq 1 25); do
    title=$(ui_window_title)
    [ "$title" = "$1" ] && { echo "ok   title '$1'"; return; }
    sleep 0.2
  done
  ui_fail "window title is '$title', expected '$1'"
}

# new_design name: a new project's first design (mitcad#145: New Project
# makes an empty project), File > New Design named in the Projects panel;
# it is recorded as a version and opens. New Design asks for the design's
# preset first (mitcad#2781): Enter takes the default, Hybrid.
new_design() {
  ui_focus_main
  ui_step "new design (search)"          ui_command "New Design"
  ui_step "the preset asked"             ui_focus_dialog '^New Design$'
  ui_step "Hybrid (Enter)"               ui_key Return
  ui_focus_main
  ui_expect_new "Projects panel: naming a new design in " "named in the Projects panel" 20
  ui_step "type its name"                xdotool type --delay 40 "$1"
  ui_step "take it (Enter)"              ui_key Return
  ui_expect_new "New Design: made " "made as a version" 20
}

# new_project_dialog: New Project opens the Start page's add card
# (mitcad#2336); its More Options... is the New Project dialog, with the
# git remote and Open It.
new_project_dialog() {
  ui_expect_new "Start page add card more at" "the add card of Projects"
  ui_step "more options"                 ui_click_logged "Start page add card more"
}

# expect_exit description: waits for the app to quit with exit code 0 (a
# crash while quitting fails here, mitcad#825).
expect_exit() {
  for _ in $(seq 1 50); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: Mitcad did not exit"
  if command -v gdb > /dev/null && [ "${UI_GDB:-0}" = 1 ]; then
    grep -q "exited normally" "$UI_LOG" || ui_fail "$1: abnormal exit"
  else
    wait "$UI_RUNNER" || ui_fail "$1: exit code $?"
  fi
  UI_RUNNER=""
  echo "ok   $1"
}

# indicator_menu "entries" description: opens the project indicator's menu
# (a click where it was logged), checks its entries, and closes it.
indicator_menu() {
  ui_mark
  ui_step "the indicator's menu"         ui_click_logged "Project indicator"
  ui_expect_new "Project indicator menu: $1" "$2"
  ui_step "close the menu (Esc)"         ui_key Escape
}

# indicator_choose "entry": opens the indicator's menu and picks an entry
# with the arrow keys, from the logged "Project indicator menu: a | b".
indicator_choose() {
  local entries index=0 found=""
  ui_mark
  ui_step "the indicator's menu"         ui_click_logged "Project indicator"
  ui_expect_new "Project indicator menu: " "the menu" > /dev/null
  entries=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "Project indicator menu: " | tail -1 |
    sed 's/.*Project indicator menu: //')
  IFS='|' read -ra items <<< "$entries"
  for item in "${items[@]}"; do
    index=$((index + 1))
    item=${item# }
    item=${item% }
    if [ "${item//…/...}" = "${1//…/...}" ]; then
      found=$index
      break
    fi
  done
  [ -n "$found" ] || ui_fail "'$1' is not in the indicator's menu: $entries"
  xdotool key --delay 80 --repeat "$found" Down
  ui_key Return
  ui_sync
}

# make_design: $WORK/block.mitcad, a design with a body (an empty design is
# no component), made once with mitcad-cli and copied.
make_design() {
  [ -f "$WORK/block.mitcad" ] && return 0
  cat > "$WORK/block.json" << 'JSON'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
JSON
  "$CLI" run "$WORK/block.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli: a design with a body"; }
}

# make_project folder design: a Local project with one design, made with
# mitcad-cli and git (tools/ui-project-test.sh makes them in New Project).
make_project() {
  make_design
  mkdir -p "$(dirname "$1")"
  "$CLI" project init "$1" --author "Ada Tester <ada@example.invalid>" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli project init $1"; }
  cp "$WORK/block.mitcad" "$1/$2.mitcad"
  in_git "$1" add "$2.mitcad"
  in_git "$1" commit -qm "Add $2.mitcad" || ui_fail "git commit in $1"
}

# make_robot_and_gear: the projects the tests of Open Project and Save to
# Project start from: ROBOT, Local ("Robot arm"), and GEAR, Cloud ("gear",
# its remote the bare repository EMPTY, synced).
make_robot_and_gear() {
  ROBOT="$DOCUMENTS/Robot arm"
  GEAR=$DOCUMENTS/gear
  EMPTY=$WORK/empty.git
  make_project "$ROBOT" "Robot arm"
  make_project "$GEAR" gear
  git init -q --bare "$EMPTY"
  in_git "$GEAR" remote add origin "$EMPTY"
  in_git "$GEAR" push -q -u origin HEAD:main 2> /dev/null || ui_fail "git push to $EMPTY"
  echo "ok   the projects are made: Robot arm (Local), gear (Cloud)"
}
