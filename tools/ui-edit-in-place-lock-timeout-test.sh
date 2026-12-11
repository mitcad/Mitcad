#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LockController.cpp app/files/MainWindowEditInPlace.cpp app/files/MainWindowLocks.cpp
# check-all sources: app/files/MainWindowLinks.cpp app/files/RemoteController.cpp app/files/MainWindowVersions.cpp
# check-all sources: app/WindowManager.cpp app/MainWindowStart.cpp
# check-all sources: core/vcs core/model/src/document/edit_in_place.rs core/model-api/src/edit_in_place.rs tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-lock-timeout.mitcad-ui tools/ui-scripts/edit-in-place-part.json
# check-all sources: tools/ui-scripts/edit-in-place-holder.json
# Edit in Place in a Cloud project with edit locks: a lock request that is
# not answered, and the edits kept by it (mitcad#4279). Two instances of
# MitCad on clones of one bare repository in a folder (no network), checked
# with the system's git; the project's idle time is 1 minute (the shortest),
# and autosave is off, so the holder's own idle lock is kept, never saved:
#   1. Ada opens holder.mitcad (driven by
#      tools/ui-scripts/edit-in-place-lock-timeout.mitcad-ui), edits the
#      linked part.mitcad in place (the mode takes its lock) and leaves the
#      edit unsaved.
#   2. Sam opens the part (read-only) and asks for its lock (Request Edit
#      Access). Ada's MitCad shows the request and nobody answers it: after
#      the idle time the lock is handed over to Sam with the edits kept
#      ("Edit in Place: ending for a lock request: part.mitcad (keep,
#      unsaved changes)").
#   3. Ada saves the kept edits with Save Source, from the question asked
#      before the part opens in a tab and from the holder's Close: both are
#      refused in words ("part.mitcad is being edited by Sam Other ...: the
#      changes made in place are not saved to it"). part.mitcad and its
#      versions stay as they were, and Sam keeps the lock.
#   4. Sam quits, which releases the lock: Ada's Save Source from the same
#      question saves the edits that were kept, a version of the part.
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-edit-in-place-lock-timeout-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-edit-in-place-lock-timeout.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
unset MITCAD_LOCK_TIME_SCALE MITCAD_TEST_INPUT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
# Autosave off (both instances share the test's settings): the holder's
# own edit lock, idle while the request waits with the edit unsaved, is
# kept and marked idle instead of saving a version.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[autosave]\nenabled=false\n' >> "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"

# A failure shows the end of both instances' logs (ui_fail_begin and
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
    grep -aE 'Edit in Place|Edit lock|Save question|Version|TestDriver|Message band: error|FAIL' "$file" 2> /dev/null |
      tail -40
    ui_keep_log "$file" "$instance"
  done
  ui_fail_end
}

# wait_for log pattern seconds: a line of a log (grep -E), else a failure.
wait_for() {
  local _
  for _ in $(seq 1 $(($3 * 10))); do
    grep -aqE "$2" "$1" && { echo "ok   $2"; return 0; }
    sleep 0.1
  done
  ui_fail "'$2' is not in $1 after $3 s"
}

# wait_count log pattern count seconds: as wait_for, the line there at
# least `count` times.
wait_count() {
  local _
  for _ in $(seq 1 $(($4 * 10))); do
    [ "$(grep -acE "$2" "$1")" -ge "$3" ] && { echo "ok   $2 ($3 times)"; return 0; }
    sleep 0.1
  done
  ui_fail "'$2' is not $3 times in $1 after $4 s"
}

# The project: part.mitcad and holder.mitcad (which links it) in a bare
# repository, edit locks on with the shortest idle time.
team=$work/team.git
seed=$work/seed
git init -q --bare "$team"
"$cli" project init "$seed" --author "Ada Tester <ada@example.invalid>" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli project init"; }
"$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$seed/part.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "the part"; }
# The holder made in the part's folder: the link is part.mitcad.
(cd "$seed" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$seed/holder.mitcad") \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "the holder"; }
python3 - "$seed/.mitcad/project.json" << 'EOF'
import json, sys

path = sys.argv[1]
marker = json.load(open(path))
marker['edit_locks'] = {'enabled': True, 'idle_minutes': 1, 'poll_seconds': 10}
with open(path, 'w') as f:
    f.write(json.dumps(marker, indent=2) + '\n')
EOF
git -C "$seed" add -A
git -C "$seed" commit -qm "Add the holder and its part"
git -C "$seed" push -q "$team" HEAD:main 2> /dev/null || ui_fail "git push to $team"
ada=$work/ada/team
sam=$work/sam/team
for who in ada sam; do
  folder=$work/$who/team
  git clone -q "$team" "$folder" 2> /dev/null || ui_fail "git clone for $who"
done
git -C "$ada" config user.name "Ada Tester"
git -C "$ada" config user.email ada@example.invalid
git -C "$sam" config user.name "Sam Other"
git -C "$sam" config user.email sam@example.invalid
part_versions() { git -C "$ada" log --format=%H -- part.mitcad | wc -l; }
cp "$ada/part.mitcad" "$work/part-original.mitcad"
[ "$(part_versions)" = 1 ] || ui_fail "part.mitcad has $(part_versions) versions at the start"

# The holders of the remote's locks: "path owner" lines.
lock_holders() {
  local ref
  for ref in $(git --git-dir="$team" for-each-ref --format='%(refname)' refs/mitcad/locks/); do
    git --git-dir="$team" show "$ref:lock.json" |
      python3 -c 'import json, sys; lock = json.load(sys.stdin); print(lock["path"], lock["owner"]["email"])'
  done
}

# holds line seconds: the remote's locks have that "path owner" line (an
# extended regex), read again until they do. The output is read whole
# before it is matched (no grep -q in a pipe under pipefail).
holds() {
  local _ holders
  for _ in $(seq 1 $(($2 * 2))); do
    holders=$(lock_holders 2> /dev/null)
    grep -qE "$1" <<< "$holders" && return 0
    sleep 0.5
  done
  return 1
}

ui_start_display

echo "--- 1. Ada edits the part in place and leaves the edit unsaved"
ui_instance ada
MITCAD_TEST_INPUT=$here/ui-scripts/edit-in-place-lock-timeout.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --open "$ada/holder.mitcad"
wait_for "$UI_LOG" '^Edit lock for Edit in Place: part[.]mitcad taken$' 180
wait_for "$UI_LOG" '^TestDriver model command: add_feature$' 120
holds '^part[.]mitcad ada@example[.]invalid$' 30 ||
  ui_fail "Ada does not hold part.mitcad during Edit in Place: $(lock_holders 2>&1)"
echo "ok   Ada holds the lock of part.mitcad during Edit in Place"

echo "--- 2. Sam asks for the lock; nobody answers, and it is handed over with the edits kept"
ui_instance sam
UI_MARK=0
ui_start_app --no-native-dialogs --open "$sam/part.mitcad"
wait_for "$UI_LOG" "^Opened $sam/part[.]mitcad" 30
wait_for "$UI_LOG" '^Edit lock held: part[.]mitcad by Ada Tester' 30
ui_focus_dialog '^Edit Lock$'
ui_step "request edit access (Alt+R)" ui_key alt+r
wait_for "$UI_LOG" '^Request Edit Access dialog: part[.]mitcad, Ada Tester$' 30
ui_focus_dialog '^Request Edit Access$'
ui_step "send the request (Enter)" ui_key Return
wait_for "$UI_LOG" '^Edit lock request sent: part[.]mitcad to Ada Tester' 30
# Ada's MitCad shows the request; nobody answers it there. After the idle
# time (1 minute) it hands the lock over and keeps the edits.
ui_instance ada
wait_for "$UI_LOG" '^Edit lock request: Sam Other asks to edit part[.]mitcad, which you are editing in place[.] ' 120
wait_for "$UI_LOG" '^Edit lock request of Sam Other not answered within 1 min: handing it over$' 180
wait_for "$UI_LOG" '^Edit in Place: ending for a lock request: part[.]mitcad [(]keep, unsaved changes[)]$' 30
wait_for "$UI_LOG" '^Edit lock for Edit in Place: part[.]mitcad handed over to Sam Other$' 60
holds '^part[.]mitcad sam@example[.]invalid$' 30 ||
  ui_fail "Sam does not hold part.mitcad after the hand-over: $(lock_holders 2>&1)"
echo "ok   the lock of part.mitcad handed over to Sam, unanswered"

echo "--- 3. Ada's Save Source of the kept edits is refused while Sam holds the lock"
# From the question before the part opens in a tab, then from the holder's
# Close.
wait_count "$UI_LOG" '^Save question: part[.]mitcad [(]in place, before it opens in a tab[)]$' 2 120
wait_count "$UI_LOG" '^Edit lock for writing: part[.]mitcad held by Sam Other: not written$' 2 120
wait_count "$UI_LOG" '^Message band: error part[.]mitcad is being edited by Sam Other [(]since [^)]*[)]: the changes made in place are not saved to it[.] ' 2 30
grep -aqE '^Edit in Place: saved ' "$UI_LOG" && ui_fail "a save in place wrote part.mitcad"
grep -aqE '^Version recorded: part[.]mitcad ' "$UI_LOG" && ui_fail "a version of part.mitcad was recorded"
cmp -s "$work/part-original.mitcad" "$ada/part.mitcad" || ui_fail "the refused Save Source wrote part.mitcad"
echo "ok   part.mitcad as it was"
[ "$(part_versions)" = 1 ] ||
  ui_fail "part.mitcad has $(part_versions) versions after the refused saves, not 1"
echo "ok   no version of part.mitcad recorded"
holds '^part[.]mitcad sam@example[.]invalid$' 30 || ui_fail "Sam lost part.mitcad: $(lock_holders 2>&1)"
echo "ok   Sam still holds the lock of part.mitcad"

echo "--- 4. Sam quits: the edits kept are saved to the part"
ui_instance sam
wait_for "$UI_LOG" '^Edit lock granted: part[.]mitcad by Ada Tester$' 60
ui_key ctrl+q
for _ in $(seq 1 400); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.05
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "Sam's MitCad did not exit"
wait "$UI_RUNNER" 2> /dev/null
UI_RUNNER=""
echo "ok   Sam quit"
for _ in $(seq 1 60); do
  holders=$(lock_holders 2> /dev/null)
  grep -qE '^part[.]mitcad ' <<< "$holders" || break
  sleep 0.5
done
grep -qE '^part[.]mitcad ' <<< "$holders" && ui_fail "Sam's lock of part.mitcad is left after he quit: $holders"
echo "ok   no lock of part.mitcad left"
: > "$work/sam-gone"
ui_instance ada
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "Ada's driver timed out"
wait "$UI_RUNNER" || ui_fail "Ada's MitCad ended with an error"
UI_RUNNER=""
grep -aq 'TestDriver: quit' "$UI_LOG" || ui_fail "Ada's driver did not finish"
cmp -s "$work/part-original.mitcad" "$ada/part.mitcad" && ui_fail "Save Source did not write the kept edits"
[ "$(part_versions)" = 2 ] || ui_fail "part.mitcad has $(part_versions) versions after Save Source, not 2"
echo "ok   the edits kept through the refused saves are saved to part.mitcad, one version"

ui_finish 'UI Edit in Place lock request not answered'
