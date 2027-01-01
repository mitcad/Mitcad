#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/VersionHistory.cpp app/files/VersionDialogs.cpp app/files/MainWindowVersions.cpp
# check-all sources: app/files/MainWindowLinks.cpp app/files/ChangedLinks.cpp app/browser/BrowserPanel.cpp app/browser/BrowserVariants.cpp
# check-all sources: core/vcs/src/milestones.rs core/vcs/src/releases.rs core/vcs/src/api.rs
# check-all sources: core/model/src/document/link_updates.rs core/model/src/document/design_digest.rs
# check-all sources: tools/ui-scripts/milestones.mitcad-ui tools/ui-scripts/milestones-only.mitcad-ui
# check-all sources: tools/ui-scripts/linked-design-part.json
# Milestones of designs (mitcad#8118) through the windows, in a project with
# version history made with mitcad-cli:
#   1. Docked (milestones.mitcad-ui): a version marked in Version History and
#      one from Save with Description; a design that links the first shows its
#      name on the linked row, beside the out-of-date mark too.
#   2. Floating (milestones-only.mitcad-ui): Milestones only; rename, remove,
#      compare, copy, restore and open on the rows it leaves.
# After each, git has the design's versions and the current release as the
# steps left them, a file per milestone and a clean status. Git's
# configuration and HOME are the test's own.
# Usage: tools/ui-milestones-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-milestones.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n' > "$GIT_CONFIG_GLOBAL"
author="Ada Tester <ada@example.invalid>"
proj=$work/shop

run_cli() {
  "$cli" "$@" > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; }
}

# run_script name what options...: MitCad driven by the script to its end.
run_script() {
  local script=$1 what=$2 _
  shift 2
  MITCAD_TEST_INPUT=$here/ui-scripts/$script ui_start_app --ui=qt --no-mcp --no-recovery "$@"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$what: the driver timed out"
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$what: MitCad ended with an error"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: quit' "$what"
}

# expect_project versions milestones: part.mitcad's versions, the
# milestones' files, one release and nothing left to commit.
expect_project() {
  local found
  found="$(git -C "$proj" log --format=%H -- part.mitcad | wc -l | tr -d ' ')"
  found+=" $(git -C "$proj" ls-files .mitcad/milestones | wc -l | tr -d ' ')"
  found+=" $(git -C "$proj" ls-files .mitcad/releases | wc -l | tr -d ' ')"
  [ "$found" = "$1 $2 1" ] || ui_fail "versions, milestones and releases: $found, not $1 $2 1"
  found=$(git -C "$proj" status --porcelain)
  [ -z "$found" ] || ui_fail "git status: $found"
  echo "ok   $1 versions, $2 milestones, one release, all recorded"
}

run_cli project init "$proj" --author "$author"
run_cli run "$here/ui-scripts/linked-design-part.json" --save "$proj/part.mitcad"
run_cli version save "$proj/part.mitcad" -m "First version" --author "$author"
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},' \
  '"corner": [20, 0], "length": 2, "width": 2, "height": 2, "operation": "new_body"}}]' > "$work/pad.json"
run_cli run "$work/pad.json" --open "$proj/part.mitcad" --save "$proj/part.mitcad"
run_cli version save "$proj/part.mitcad" -m "A pad" --author "$author"
printf '%s\n' '[{"cmd": "insert_component", "path": "part.mitcad"}]' > "$work/holder.json"
cd "$proj" || exit 2
run_cli run "$work/holder.json" --save "$proj/holder.mitcad"
run_cli version save "$proj/holder.mitcad" -m "The holder" --author "$author"
cd "$root" || exit 2

ui_start_display
run_script milestones.mitcad-ui "Docked: milestones marked, and shown on a linked row" --open "$proj/holder.mitcad"
expect_project 4 2
run_script milestones-only.mitcad-ui "Floating: Milestones only and what its rows offer" \
  --chrome=floating --open "$proj/part.mitcad"
expect_project 5 1
ui_finish 'UI milestones'
