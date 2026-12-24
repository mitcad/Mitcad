# SPDX-License-Identifier: MIT
# Shared by the tests of a Cloud project's edit locks (mitcad#89, split by
# mitcad#6064): tools/ui-locks-test.sh (asking, granting, declining, a killed
# holder, a newer version), tools/ui-locks-take-over-test.sh (another window,
# the details, live updates), tools/ui-locks-idle-test.sh (idle time, remotes
# without locks or out of reach) and tools/ui-locks-replace-test.sh (documents
# replaced and saved elsewhere during a sync conflict). Source this file; it
# is not a script. It sources ui-test-lib.sh, gives the test a folder (WORK),
# a HOME and git settings of its own, and has their helpers.

source "$(dirname "${BASH_SOURCE[0]}")/ui-test-lib.sh"
# New and Open replace the design, as these steps expect (mitcad#1172).
ui_open_in_current_window
# The shortcut diagnosis (app/framework/TypedTextLog.hpp): the windows'
# activation, which ui_key_ready waits for, and the way of each key, so that a
# Ctrl+Alt+Y that starts no Sync says why (mitcad#2206).
export MITCAD_LOG_SHORTCUTS=1

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
SOURCE=$(cd "$(dirname "$0")" && pwd)/cli/tests/v1_boss.mitcad

WORK=$(mktemp -d /tmp/mitcad-ui-locks.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export HOME=$WORK/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$WORK/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_TEST_REMOTE_RETRY_SECONDS=2
unset MITCAD_LOCK_TIME_SCALE

in_git() {
  local folder=$1
  shift
  git -C "$folder" "$@"
}

# A failure shows the end of every instance's log (ui_fail_begin and
# ui_fail_end: also when it happens inside a subshell, mitcad#3688).
ui_fail() {
  local instance name file
  ui_fail_begin
  echo "FAIL: $1"
  for instance in $UI_INSTANCES; do
    name="UI_INSTANCE_${instance}_LOG"
    file=${!name:-}
    [ "$instance" = "$UI_CURRENT" ] && file=$UI_LOG
    echo "--- the log of $instance ($file):"
    tail -n 80 "$file" 2> /dev/null |
      grep -avE '^(Ribbon|Timeline|Browser|View area|View home|Body F|Layout grid|Sync [0-9]|\[New|\[Thread)' | tail -40
    ui_keep_log "$file" "$instance"
  done
  ui_fail_end
}

# file_d3 project-file: d3 of a design ([value]).
file_d3() {
  python3 - "$1" << 'EOF'
import json, sys

doc = json.load(open(sys.argv[1]))
print([p['value'] for p in doc['parameters'] if p['name'] == 'd3'])
EOF
}

# expect_d3 file value description
expect_d3() {
  local d3
  d3=$(file_d3 "$1")
  [ "$d3" = "[$2]" ] || ui_fail "$3: d3 is $d3 in $1, expected $2"
  echo "ok   $3"
}

# A project of a design in a bare repository: make_project bare idle poll
# [broker] (the edit locks' idle time and poll interval for everyone, and
# the live updates' broker).
make_project() {
  local bare=$1 seed=$WORK/seed-$RANDOM
  git init -q --bare "$bare"
  "$CLI" project init "$seed" --author "Ada Tester <ada@example.invalid>" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli project init"; }
  cp "$SOURCE" "$seed/part.mitcad"
  python3 - "$seed/.mitcad/project.json" "$2" "$3" "${4:-}" << 'EOF'
import json, sys

path = sys.argv[1]
marker = json.load(open(path))
marker['edit_locks'] = {'enabled': True, 'idle_minutes': int(sys.argv[2]), 'poll_seconds': int(sys.argv[3])}
if sys.argv[4]:
    marker['live_updates'] = {'broker': sys.argv[4]}
with open(path, 'w') as f:
    f.write(json.dumps(marker, indent=2) + '\n')
EOF
  in_git "$seed" add -A
  in_git "$seed" commit -qm "Add part.mitcad"
  in_git "$seed" push -q "$bare" HEAD:main 2> /dev/null || ui_fail "git push to $bare"
  rm -rf "$seed"
}

# clone bare folder name email: a clone of someone's, the author in its
# configuration.
clone() {
  git clone -q "$1" "$2" 2> /dev/null || ui_fail "git clone $1"
  in_git "$2" config user.name "$3"
  in_git "$2" config user.email "$4"
}

# The lock refs of a bare repository, and the email of a lock's holder.
lock_refs() { git --git-dir="$1" for-each-ref --format='%(refname)' refs/mitcad/locks/ | wc -l; }
request_refs() { git --git-dir="$1" for-each-ref --format='%(refname)' refs/mitcad/lock-requests/ | wc -l; }
lock_holder() {
  local ref
  ref=$(git --git-dir="$1" for-each-ref --format='%(refname)' refs/mitcad/locks/ | head -1)
  [ -n "$ref" ] && git --git-dir="$1" show "$ref:lock.json" |
    python3 -c 'import json, sys; print(json.load(sys.stdin)["owner"]["email"])'
}
expect_holder() {
  local holder
  holder=$(lock_holder "$1")
  [ "$holder" = "$2" ] || ui_fail "$3: the lock's holder is '$holder', expected '$2'"
  echo "ok   $3"
}

# start instance scale file [arguments...]: an instance of Mitcad with the
# lock clock that many times as fast, the design opened.
start() {
  local name=$1 scale=$2 file=$3
  shift 3
  ui_instance "$name"
  # The log starts afresh: what follows counts from its start.
  UI_MARK=0
  MITCAD_LOCK_TIME_SCALE=$scale ui_start_app --no-native-dialogs --open "$file" "$@"
  ui_expect_log "Opened $file" "$name: $(basename "$file") opened" > /dev/null
}

# quit instance: Ctrl+Q, Mitcad ends (its edit lock released); up to 20 s.
quit() {
  ui_instance "$1"
  ui_key ctrl+q
  for _ in $(seq 1 400); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.05
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: Mitcad did not exit"
  wait "$UI_RUNNER" 2> /dev/null
  UI_RUNNER=""
  echo "ok   $1 quit"
}

# indicator_choose "entry": the project indicator's menu, an entry picked
# with the arrow keys (from the logged "Project indicator menu: a | b").
indicator_choose() {
  local entries index=0 found="" item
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

# banner_click button description: a click on a button of the banner under
# the toolbar, once the window has settled; once more when the click did
# not reach it (a window that turned read-only a moment ago may still be
# laid out again).
banner_click() {
  local start
  ui_sync
  start=$(wc -l < "$UI_LOG")
  ui_step "$2"                            ui_click_logged "Lock banner $1"
  for _ in $(seq 1 10); do
    tail -n +$((start + 1)) "$UI_LOG" | sed "s/…/.../g" | grep -qF "Lock banner: ${1//…/...}" && return 0
    sleep 0.2
  done
  echo "note: the click did not reach the banner's $1: once more"
  ui_step "$2 (again)"                    ui_click_logged "Lock banner $1"
}

# request message: Request Edit Access in the banner, with a message.
request() {
  banner_click "Request Edit Access..." "request edit access (banner)"
  ui_focus_dialog '^Request Edit Access$'
  if [ -n "$1" ]; then
    ui_step "a message"                   ui_type_text "$1"
  fi
  ui_step "send (Enter)"                  ui_key Return
  ui_focus_main
}

# The lock clock 4 times as fast: polls every 2.5 s, a receipt due within
# 5 s, the idle time (10 minutes) 2.5 minutes, longer than any step here.
SCALE=4
