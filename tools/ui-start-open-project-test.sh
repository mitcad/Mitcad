#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/MainWindowProjects.cpp app/files/MainWindowOpenSave.cpp
# check-all sources: app/MainWindowStart.cpp app/projects/MainWindowProjectsPanel.cpp app/projects/ProjectsTree.cpp
# check-all sources: app/projects/ProjectsReadCache.cpp app/projects/ProjectPicker.cpp tools/cli
# Open Project… browses, and new work begun on the Start page offers the
# project it shows (mitcad#5750), through the real UI, on three Local
# projects of the projects folder: Alpha (top.mitcad, and sub/ with one and
# two and the folder parts/), Beta (beta.mitcad; its reads held on purpose
# where the order matters, MITCAD_TEST_SLOW_PROJECT: hold_beta, let_beta_go)
# and Empty (no designs; its last design named in
# its folder is missing); a Cloud project Gamma (gamma.mitcad, edit locks
# on, a bare repository in a folder as its remote; made before step 5, as a
# remote project known changes step 2's first Save); and Old, a project
# without versions outside any repository. Alpha's folder sub/ is the Start
# page's remembered place, and the file dialog remembers Beta's folder.
# The result lines give the shown project's read time at launch and at a
# refresh ("timing …"), so that the checks keep it for the same fixtures
# (mitcad#5824); the whole read's time is as long as the test holds Beta.
#   1. Floating, the Start page at launch: Alpha/sub/ is read alone first
#      and shows its designs while the whole read is held; no design
#      file is opened (the launch's empty untitled design is mitcad#5671's).
#   2. The page's New Design: an untitled design whose first Save offers
#      Alpha/sub/ in the project picker; cancelled, nothing is written;
#      Another Folder… saves it elsewhere, both while the picker's own read
#      of the projects is held: closing the picker does not wait for it
#      (mitcad#6064); the next one saved there goes
#      into Alpha/sub/, which the page then lists with three designs.
#   2b. Removals on refresh (mitcad#5824): two.mitcad and the folder parts/
#      taken out of Alpha/sub/ while the page shows it; the page shown again
#      lists the place without them, and a whole read that began before the
#      removal and ends after does not bring them back. Shown once more, the
#      user goes to Alpha's top while the whole read is held: when it
#      ends, the page stays there.
#   3. Open Project… from the page, Beta double-clicked in the project
#      picker: its designs on the page, none opened; its card chosen opens
#      it once; Save As of that design offers Beta, not the page's project.
#   4. Open Project…, Empty chosen with Enter: an empty place, nothing opened
#      (its missing last design is not looked for).
#   5. Docked, a restart: the projects of the last run's reads show at once,
#      before the whole read ends; that read lists Gamma, made meanwhile,
#      and reads nothing of the untouched Alpha again (mitcad#6128). Open
#      Project… of Alpha, its top on the page, top.mitcad
#      chosen there opens once. Open Project… of Gamma (the command search):
#      on the page, no edit lock taken while browsing (none asked for in
#      the log, no lock ref in its remote, mitcad#5824); gamma.mitcad
#      chosen there takes its edit lock (the check sees a lock).
#   6. Docked, old.mitcad opened: the Projects panel's Open Project of its
#      project without versions browses as Open Project… does
#      (mitcad#5824): the history starts, the project shows on the Start
#      page, no design opened and no edit lock taken.
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so paths can be typed into them.
# Usage: tools/ui-start-open-project-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-open-project.XXXXXX") || exit 2
# A project without versions whose history can start must not be inside
# another git repository (the source tree's build folder is, where the work
# folder is without a TMPDIR): its own folder outside it.
outside=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-start-open-project.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}" "${outside:?}"' EXIT

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
export MITCAD_PROJECTS_DIR=$work/projects
alpha=$MITCAD_PROJECTS_DIR/Alpha
beta=$MITCAD_PROJECTS_DIR/Beta
empty=$MITCAD_PROJECTS_DIR/Empty
gamma=$MITCAD_PROJECTS_DIR/Gamma
gamma_remote=$work/gamma.git
old=$outside/Old
elsewhere=$work/elsewhere
mkdir -p "$MITCAD_PROJECTS_DIR" "$elsewhere"
project_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
in_git() {
  git -C "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "git -C $*"; exit 1; }
}
project_cli project init "$alpha" --author "$author"
mkdir -p "$alpha/sub/parts"
for design in top sub/one sub/two sub/parts/three; do
  project_cli run "$here/ui-scripts/start-page.json" --save "$alpha/$design.mitcad"
  project_cli version save "$alpha/$design.mitcad" -m "Add $design" --author "$author"
done
project_cli project init "$beta" --author "$author"
project_cli run "$here/ui-scripts/start-page.json" --save "$beta/beta.mitcad"
project_cli version save "$beta/beta.mitcad" -m "Add beta" --author "$author"
project_cli project init "$empty" --author "$author"
# Empty's design opened last, which is not there any more.
mkdir -p "$empty/.mitcad/local"
printf '{"format": "mitcad-local", "version": 1, "last_design": "gone.mitcad"}\n' \
  > "$empty/.mitcad/local/recent.json"
# Gamma, the Cloud project, is made before step 5 only: a remote project
# known makes the first Save of a new design ask where to save (step 2
# expects the project picker at once).
# Old: a project without versions, outside any git repository.
if git -C "$outside" rev-parse --git-dir > /dev/null 2>&1; then
  ui_fail "$outside is inside a git repository: Old's history could not start there"
  exit 1
fi
project_cli project init "$old" --no-history
project_cli run "$here/ui-scripts/start-page.json" --save "$old/old.mitcad"
echo "ok   the projects are made"

# The Start page remembers Alpha's folder sub/, the file dialog Beta's
# folder; a new design is a Hybrid one without asking.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[start]\nbrowseRow=project\nbrowseRoot=%s\nbrowseFolder=sub\n\n[fileDialogs]\nopen=%s\n\n[documents]\nnewDesignPreset=hybrid\n' \
  "$alpha" "$beta" >> "$UI_CONFIG/Mitcad/Mitcad.conf"

# hold_beta: every read of Beta from now on waits (the file is there,
# MITCAD_TEST_SLOW_PROJECT) until let_beta_go: a slow project for exactly as
# long as the order matters, whatever the machine's load (mitcad#6064).
hold=$work/hold-beta
hold_beta() { : > "$hold"; }
let_beta_go() { mv "$hold" "$work/let-go" || ui_fail "letting Beta's reads go"; }

# window_answers description: the window takes input now, while Beta's read
# is held: the application answers a sync key within 10 s.
window_answers() {
  local before
  [ -e "$hold" ] || ui_fail "$1: Beta's read is not held: nothing to check"
  before=$(grep -c '^Sync [0-9]*$' "$UI_LOG")
  UI_SYNC_WAIT=10 ui_sync
  [ "$(grep -c '^Sync [0-9]*$' "$UI_LOG")" -gt "$before" ] || ui_fail "$1: the window took no input"
  echo "ok   $1"
}

# no_open_since_mark description: no design file opened since the mark.
# The launch's empty untitled design (`Opened the new design with …`) is
# not a design read from a file; the launch's tab is mitcad#5671's work.
no_open_since_mark() {
  local opened
  opened=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Opened " | grep -v "^Opened the new design " | head -1)
  if [ -n "$opened" ]; then
    ui_fail "$1: $opened"
  fi
  echo "ok   $1"
}

# no_lock_since_mark description: no design edit lock asked for or taken
# since the mark: a Cloud project's (`Edit lock: taking`, `Edit lock taken`)
# or a loose design's owner file (`Design lock taken`).
no_lock_since_mark() {
  local lock
  lock=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
    grep -E "^(Edit lock: taking |Edit lock taken: |Design lock taken: |Design lock: taking )" | head -1)
  if [ -n "$lock" ]; then
    ui_fail "$1: $lock"
  fi
  echo "ok   $1"
}

# lock_refs: the edit locks in Gamma's remote (its lock refs).
lock_refs() { git --git-dir="$gamma_remote" for-each-ref --format='%(refname)' refs/mitcad/locks/ | wc -l; }

# reads_done from description: waits (up to 40 s) until the Start page's
# whole read that started last after line `from` of the log has ended
# ("Start page projects: reading all", then "all read in"), seen twice
# 0.4 s apart: a read that ends can start the next one at once.
reads_done() {
  local started ended seen=0
  for _ in $(seq 1 100); do
    started=$(tail -n +$(($1 + 1)) "$UI_LOG" | grep -n -F "Start page projects: reading all" | tail -1 | cut -d: -f1)
    ended=$(tail -n +$(($1 + 1)) "$UI_LOG" | grep -n -F "Start page projects: all read in " | tail -1 | cut -d: -f1)
    if [ -n "$started" ] && [ -n "$ended" ] && [ "$ended" -gt "$started" ]; then
      seen=$((seen + 1))
      if [ "$seen" -ge 2 ]; then
        echo "ok   $2"
        return
      fi
    else
      seen=0
    fi
    sleep 0.4
  done
  ui_fail "$2: no whole read of the Start page ended after line $1 of the log"
}

# read_ms from text: the milliseconds of the first "Start page projects:
# <text> <n> ms" after line `from` of the log ("Alpha read first in"); "?"
# when there is none.
read_ms() {
  local ms
  ms=$(tail -n +$(($1 + 1)) "$UI_LOG" | grep -o "^Start page projects: $2 [0-9]* ms" | head -1 |
    sed 's/.* \([0-9]*\) ms$/\1/')
  echo "${ms:-?}"
}

# designs_in folder count description: the .mitcad files in a folder.
designs_in() {
  local count
  count=$(find "$1" -maxdepth 1 -name '*.mitcad' | wc -l)
  [ "$count" = "$2" ] || ui_fail "$3: $count designs in $1, expected $2"
  echo "ok   $3"
}

# open_project_from_start: the Start page's Open Project… tile, the project
# picker once it lists the projects.
open_project_from_start() {
  ui_mark
  ui_expect_log "Start page action Open Project at " "the page's Open Project…"
  ui_step "open project (the page)"      ui_click_logged "Start page action Open Project"
  ui_expect_new "Project picker Open a Project: a project, reading the projects" "the project picker"
  ui_focus_dialog '^Open a Project$'
}

ui_start_display

# In the Docked twin too: step 5 checks that the next start shows the projects
# these steps read, and reads nothing of the untouched Alpha again (mitcad#7779).
echo "--- 1. Floating: the Start page at launch shows Alpha/sub/ first, nothing opened"
export MITCAD_START_PAGE=1
export MITCAD_TEST_SLOW_PROJECT=Beta=$hold
hold_beta
ui_start_app --no-native-dialogs --chrome=floating
UI_MARK=0 # a new log
ui_expect_log "Start page at launch: shown" "the Start page at launch"
ui_expect_new "Start page projects: Alpha read first in " "the shown project read alone first" 20
ui_expect_new "Start page place: Alpha/sub/ (1 folders, 2 designs)" "Alpha/sub/ with its designs" 20
place_line=$(grep -n -F "Start page place: Alpha/sub/ (1 folders, 2 designs)" "$UI_LOG" | head -1 | cut -d: -f1)
whole_line=$(grep -n -F "Start page projects: all read in " "$UI_LOG" | head -1 | cut -d: -f1)
if [ -n "$whole_line" ]; then
  ui_fail "the whole read ended while Beta was held (line $whole_line; Alpha/sub/ showed in line $place_line)"
fi
echo "ok   Alpha/sub/ shown before the slow whole read ended"
no_open_since_mark "nothing opened at launch"
let_beta_go
ui_expect_new "Start page projects: all read in " "the whole read, the slow project too" 40
launch_first_ms=$(read_ms 0 "Alpha read first in")
echo "ok   timing at launch: Alpha read first in $launch_first_ms ms"

echo "--- 2. New Design from the page: its first save offers Alpha/sub/"
ui_mark
ui_step "new design (the page)"          ui_click_logged "Start page action New Design"
ui_expect_new "New Design: an untitled design; its first save offers $alpha, folder sub" \
  "an untitled design, Alpha/sub/ kept for its save"
ui_focus_main
# The picker's own read is held until the file is saved elsewhere: the
# projects shown are those of the page's read, and neither Cancel nor
# Another Folder… waits for the read (mitcad#6064).
hold_beta
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Project picker Save in a Project: a place, reading the projects" "the project picker, not the file dialog"
ui_expect_new "Project picker selected Alpha/sub/" "Alpha/sub/ offered"
ui_focus_dialog '^Save in a Project$'
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Project picker Save in a Project: cancelled" "cancelled"
window_answers "Cancel closed the picker at once, its read still running"
ui_focus_main
designs_in "$alpha/sub" 2 "nothing written in Alpha/sub/"
ui_expect_none -E "^Saved " "nothing saved"
ui_mark
ui_step "save again (Ctrl+S)"            ui_key ctrl+s
ui_expect_new "Project picker selected Alpha/sub/" "Alpha/sub/ offered again"
ui_focus_dialog '^Save in a Project$'
ui_step "another folder (Alt+A)"         ui_key alt+a
ui_expect_new "Project picker Save in a Project: another folder" "the file dialog instead"
ui_step "a folder outside projects"      ui_type_path "Save As" "$elsewhere/loose.mitcad"
ui_focus_main
ui_expect_new "Saved $elsewhere/loose.mitcad" "saved where chosen"
window_answers "saved while the picker's reads still run"
let_beta_go
designs_in "$alpha/sub" 2 "still nothing in Alpha/sub/"
ui_mark
ui_step "the Start tab"                  ui_click_tab START
ui_expect_new "Start page place: Alpha/sub/ (1 folders, 2 designs)" "the page shows Alpha/sub/ again" 20
ui_step "new design (the page)"          ui_click_logged "Start page action New Design"
ui_expect_new "New Design: an untitled design; its first save offers $alpha, folder sub" "Alpha/sub/ kept again"
ui_focus_main
ui_mark
ui_step "save (Ctrl+S)"                  ui_key ctrl+s
ui_expect_new "Project picker selected Alpha/sub/" "Alpha/sub/ offered"
ui_focus_dialog '^Save in a Project$'
ui_step "save there (Enter)"             ui_key Return
ui_expect_new "Project picker Save in a Project: chose $alpha/sub/Untitled.mitcad" "Alpha/sub/ confirmed"
ui_expect_new "Saved $alpha/sub/Untitled.mitcad" "saved in Alpha/sub/" 20
ui_focus_main
designs_in "$alpha/sub" 3 "the new design is in Alpha/sub/"
hold_beta
ui_mark
ui_step "the Start tab"                  ui_click_tab START
ui_expect_new "Start page place: Alpha/sub/ (1 folders, 3 designs)" "the page lists the design added" 20

echo "--- 2b. Removals while the page shows Alpha/sub/: the refresh lists them, a newer choice stays"
# Taken out of the project as a file manager would, at once: the whole read
# that the page's show above began (Beta held in it) still runs.
mkdir -p "$work/removed"
mv "$alpha/sub/two.mitcad" "$alpha/sub/parts" "$work/removed/" || ui_fail "moving two.mitcad and parts/ out of Alpha/sub/"
ui_mark
ui_step "the design's tab"               ui_click_logged "Document tab shown"
ui_expect_new "Start page hidden" "the Start page left"
ui_mark
refresh_mark=$UI_MARK
ui_step "the Start tab"                  ui_click_tab START
ui_expect_new "Start page shown" "the Start page shown again"
ui_expect_new "Start page place: Alpha/sub/ (0 folders, 2 designs)" "the refresh lists the design and the folder removed" 20
fresh_line=$(tail -n +$((refresh_mark + 1)) "$UI_LOG" | grep -n -F "Start page place: Alpha/sub/ (0 folders, 2 designs)" |
  head -1 | cut -d: -f1)
fresh_line=$((refresh_mark + fresh_line))
let_beta_go
reads_done "$refresh_mark" "the whole reads begun before and after the removal ended"
ui_sync
stale=$(tail -n +$((fresh_line + 1)) "$UI_LOG" | grep "^Start page place: Alpha/sub/ " |
  grep -v -F "Start page place: Alpha/sub/ (0 folders, 2 designs)" | head -1)
[ -z "$stale" ] || ui_fail "a whole read begun before the removal listed the removed ones again: $stale"
grep -qF "Start page projects: $alpha kept as read first" < <(tail -n +$((refresh_mark + 1)) "$UI_LOG") ||
  ui_fail "no older whole read ended after the refresh's own read of Alpha: nothing to check"
echo "ok   the older whole read ended after the refresh's own read of Alpha; Alpha kept as read then"
echo "ok   the removed design and folder did not come back"
# Shown once more: while its slow whole read runs, the user goes to Alpha's
# top; the read that ends does not take the page back to Alpha/sub/.
ui_mark
ui_step "the design's tab"               ui_click_logged "Document tab shown"
ui_expect_new "Start page hidden" "the Start page left"
hold_beta
ui_mark
show_mark=$UI_MARK
ui_step "the Start tab"                  ui_click_tab START
ui_expect_new "Start page shown" "the Start page shown again"
ui_expect_new "Start page projects: Alpha read first in " "Alpha read alone first" 20
ui_expect_new "Start page crumb Alpha at " "the page's path to Alpha's top" 20
ui_mark
ui_step "Alpha's top (the path)"         ui_click_logged "Start page crumb Alpha"
ui_expect_new "Start page place: Alpha (1 folders, 1 designs)" "the user's newer choice: Alpha's top" 20
choice_line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -n -F "Start page place: Alpha (1 folders, 1 designs)" |
  head -1 | cut -d: -f1)
choice_line=$((UI_MARK + choice_line))
if grep -q "^Start page projects: all read in " < <(head -n "$choice_line" "$UI_LOG" | tail -n +$((show_mark + 1))); then
  ui_fail "the slow whole read ended before the user's choice: nothing to check it against"
fi
echo "ok   chosen while the whole read ran"
let_beta_go
reads_done "$show_mark" "the whole read ended after the choice"
ui_sync
moved=$(tail -n +$((choice_line + 1)) "$UI_LOG" | grep -E "^Start page (place|recent designs)" |
  grep -v -F "Start page place: Alpha (1 folders, 1 designs)" | head -1)
[ -z "$moved" ] || ui_fail "the read replaced the user's newer choice: $moved"
echo "ok   the page stays at Alpha's top"
refresh_first_ms=$(read_ms "$show_mark" "Alpha read first in")
echo "ok   timing at a refresh: Alpha read first in $refresh_first_ms ms"

echo "--- 3. Open Project…, Beta double-clicked: its designs on the page, one chosen once"
open_project_from_start
ui_expect_new "Project picker row Beta at " "Beta listed" 30
ui_double_click_expect "Project picker row Beta" "Project picker Open a Project: chose $beta" "Beta double-clicked"
ui_expect_new "Open Project: $beta shown on the Start page, no design opened" "Beta on the Start page" 20
ui_expect_new "Start page place: Beta (0 folders, 1 designs)" "Beta's design listed" 20
no_open_since_mark "Open Project opened no design"
ui_focus_main
ui_expect_new "Start page card Beta/beta.mitcad at " "beta's card" 20
ui_step "choose beta"                    ui_click_logged "Start page card Beta/beta.mitcad"
ui_expect_new "Opened $beta/beta.mitcad" "beta opened once chosen" 30
ui_focus_main
# A design opened in a new tab first logs that tab's empty untitled design
# (`Opened the new design with …`); only designs read from a file count.
opens=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Opened " | grep -v "^Opened the new design " | grep -c "^Opened ")
[ "$opens" = 1 ] || ui_fail "$opens designs opened, expected 1"
echo "ok   one design opened"
ui_mark
ui_step "save as (Ctrl+Shift+S)"         ui_key ctrl+shift+s
ui_expect_new "Save As dialog place: projects" "Save As starts at A project" 20
ui_focus_dialog '^Save As$'
ui_step "a project (Enter)"              ui_key Return
ui_expect_new "Project picker Save in a Project: a place, reading the projects" "the project picker"
ui_expect_new "Project picker selected Beta" "Beta's design offers Beta, not the page's project"
ui_expect_none -E "^Project picker selected Alpha" "Beta's design is not offered Alpha"
ui_focus_dialog '^Save in a Project$'
ui_step "cancel (Esc)"                   ui_key Escape
ui_expect_new "Project picker Save in a Project: cancelled" "cancelled"
ui_focus_main

echo "--- 4. Open Project…, Empty with Enter: an empty place, nothing opened"
ui_mark
ui_step "the Start tab"                  ui_click_tab START
ui_expect_new "Start page shown" "the Start page"
open_project_from_start
ui_expect_new "Project picker row Empty at " "Empty listed" 30
ui_step "Empty"                          ui_click_logged "Project picker row Empty"
ui_expect_new "Project picker selected Empty" "selected"
ui_step "open (Enter)"                   ui_key Return
ui_expect_new "Project picker Open a Project: chose $empty" "chosen with Open"
ui_expect_new "Open Project: $empty shown on the Start page, no design opened" "Empty on the Start page" 20
ui_expect_new "Start page place: Empty (0 folders, 0 designs)" "no designs in it" 20
no_open_since_mark "nothing opened, its missing last design not looked for"
ui_focus_main
ui_key ctrl+q
expect_exit "exited"

echo "--- 5. Docked: Open Project… of Alpha, a design chosen there"
unset MITCAD_TEST_SLOW_PROJECT
# Gamma: a Cloud project (its repository follows a remote, a bare one in a
# folder); edit locks are on by default. Made only now, with the app
# closed: a remote project known changes step 2's first Save (it asks
# where to save before the project picker).
git init -q --bare "$gamma_remote" || { ui_fail "git init --bare $gamma_remote"; exit 1; }
project_cli project init "$gamma" --author "$author"
project_cli run "$here/ui-scripts/start-page.json" --save "$gamma/gamma.mitcad"
project_cli version save "$gamma/gamma.mitcad" -m "Add gamma" --author "$author"
in_git "$gamma" remote add origin "$gamma_remote"
in_git "$gamma" push -q -u origin HEAD:main
echo "ok   Gamma made (Cloud, its remote a bare repository in a folder)"
if ui_layout_part docked; then
  ui_start_app --no-native-dialogs --chrome=docked
  UI_MARK=0 # a new log
  ui_expect_log "Start page at launch: shown" "the Start page at launch (Docked)"
  ui_expect_new "Start page projects: shown from earlier reads, 3 projects, read again" \
    "the last run's projects shown at once" 20
  ui_expect_new "Start page projects: read times: " "the whole read behind them" 40
  shown_line=$(grep -n -F "Start page projects: shown from earlier reads, " "$UI_LOG" | head -1 | cut -d: -f1)
  whole_line=$(grep -n -F "Start page projects: all read in " "$UI_LOG" | head -1 | cut -d: -f1)
  [ "$shown_line" -lt "$whole_line" ] || ui_fail "the last run's projects showed only after the whole read"
  times=$(grep -F "Start page projects: read times: " "$UI_LOG" | head -1)
  grep -qE " Alpha project_tree [0-9]+ ms, presets [0-9]+ ms, unchanged( \||$)" <<< "$times" ||
    ui_fail "the untouched Alpha was read again: $times"
  echo "ok   nothing of the untouched Alpha read again"
  grep -qE " Gamma project_tree [0-9]+ ms, presets [0-9]+ ms, 1 files read, history read( \||$)" <<< "$times" ||
    ui_fail "Gamma, made since the last run, was not read: $times"
  ui_expect_new "Gamma (cloud)" "Gamma, made since the last run, listed" 20
  open_project_from_start
  ui_expect_new "Project picker row Alpha at " "Alpha listed" 30
  ui_step "Alpha"                          ui_click_logged "Project picker row Alpha"
  ui_expect_new "Project picker selected Alpha" "selected"
  ui_step "open (Enter)"                   ui_key Return
  ui_expect_new "Open Project: $alpha shown on the Start page, no design opened" "Alpha on the Start page" 20
  ui_expect_new "Start page place: Alpha (1 folders, 1 designs)" "its top: sub/ and top" 20
  no_open_since_mark "Open Project opened no design (Docked)"
  ui_focus_main
  ui_expect_new "Start page card Alpha/top.mitcad at " "top's card" 20
  ui_step "choose top"                     ui_click_logged "Start page card Alpha/top.mitcad"
  ui_expect_new "Opened $alpha/top.mitcad" "top opened once chosen" 30
  ui_focus_main

  echo "--- 5b. Docked: Open Project… of Gamma (Cloud, edit locks on): no edit lock while browsing"
  ui_mark
  ui_step "open project (search)"          ui_command "Open Project"
  ui_expect_new "Project picker Open a Project: a project, reading the projects" "the project picker"
  gamma_key=""
  for _ in $(seq 1 100); do
    gamma_key=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "^Project picker project " | grep -F ": cloud, $gamma" |
      tail -1 | sed 's/^Project picker project \(.*\): cloud, .*$/\1/')
    [ -n "$gamma_key" ] && break
    sleep 0.2
  done
  [ -n "$gamma_key" ] || ui_fail "Gamma is not listed as a Cloud project in the project picker"
  echo "ok   Gamma listed as a Cloud project ($gamma_key)"
  ui_focus_dialog '^Open a Project$'
  ui_expect_new "Project picker row $gamma_key at " "its row" 30
  ui_step "Gamma"                          ui_click_logged "Project picker row $gamma_key"
  ui_expect_new "Project picker selected $gamma_key" "selected"
  ui_step "open (Enter)"                   ui_key Return
  ui_expect_new "Open Project: $gamma shown on the Start page, no design opened" "Gamma on the Start page" 20
  ui_expect_new "Start page place: Gamma (0 folders, 1 designs)" "its design listed" 20
  reads_done "$UI_MARK" "the page's reads ended"
  ui_sync
  no_open_since_mark "Open Project opened no design (Gamma)"
  no_lock_since_mark "Open Project and the page took no edit lock"
  [ "$(lock_refs)" = 0 ] || ui_fail "Gamma's remote has $(lock_refs) lock refs while the page only shows the project"
  echo "ok   no lock ref in Gamma's remote"
  ui_focus_main
  ui_expect_new "Start page card Gamma/gamma.mitcad at " "gamma's card" 20
  ui_mark
  ui_step "choose gamma"                   ui_click_logged "Start page card Gamma/gamma.mitcad"
  ui_expect_new "Opened $gamma/gamma.mitcad" "gamma opened once chosen" 30
  # The control: the design chosen takes its edit lock, so the checks above
  # would have seen one.
  ui_expect_new "Edit lock taken: gamma.mitcad" "the design chosen takes its edit lock" 30
  [ "$(lock_refs)" = 1 ] || ui_fail "Gamma's remote has $(lock_refs) lock refs, expected 1 once gamma.mitcad is open"
  echo "ok   its lock ref in Gamma's remote"
  ui_focus_main
  ui_key ctrl+q
  expect_exit "exited, the edit lock released" 30
fi

echo "--- 6. Docked, old.mitcad open: the Projects panel's Open Project of its project without versions browses"
if ui_layout_part docked; then
  ui_start_app --no-native-dialogs --chrome=docked --open "$old/old.mitcad"
  UI_MARK=0 # a new log
  ui_expect_log "Opened $old/old.mitcad" "old.mitcad opened"
  ui_expect_log "Project: no versions Old at $old" "its project has no versions"
  ui_focus_main
  ui_expect_log "Projects panel at the start: " "the Projects panel's state at the start"
  ui_mark
  # Its visibility is a kept choice of the layout (the earlier Docked run may
  # have shown it); the Projects command toggles it, so it is used only when
  # the panel starts hidden.
  if grep -q "^Projects panel at the start: shown" "$UI_LOG"; then
    echo "ok   the Projects panel shown at the start (as chosen)"
  else
    ui_step "projects panel (search)"      ui_command "Projects"
    ui_expect_new "Projects panel: shown" "the Projects panel"
  fi
  ui_expect_log "Projects row Old at " "Old listed (open)"
  ui_mark
  ui_step "right-click Old"                ui_click_logged "Projects row Old" 3
  ui_expect_new "Context menu: " "its menu"
  ui_step "open project"                   ui_menu_choose "Open Project"
  ui_expect_new "Projects panel: Open Project of $old" "the panel's Open Project"
  ui_expect_new "Open Project: $old: project" "the folder inspected"
  ui_expect_new "Version history started in $old: version " "its history starts" 20
  ui_expect_new "Open Project: $old shown on the Start page, no design opened" "Old on the Start page, as Open Project… shows it" 20
  ui_expect_new "Start page place: Old (0 folders, 1 designs)" "its design listed" 20
  reads_done "$UI_MARK" "the page's reads ended"
  ui_sync
  no_open_since_mark "the panel's Open Project opened no design"
  no_lock_since_mark "the panel's Open Project took no edit lock"
  ui_focus_main
  ui_key ctrl+q
  expect_exit "exited"
fi

ui_finish "UI Open Project on the Start page, new work saved in the page's project (timings: Alpha read first in $launch_first_ms ms at launch, in $refresh_first_ms ms at a refresh)"
