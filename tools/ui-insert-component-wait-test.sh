#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/files/MainWindowFiles.cpp app/files/MainWindowArrivals.cpp app/files/RemoteTask.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverOrbitCenter.cpp
# check-all sources: core/model/src/document/link_parts.rs core/model-api/src/components.rs tools/cli
# check-all sources: tools/ui-scripts/insert-component-wait.mitcad-ui tools/ui-scripts/insert-component-wait-open.json
# check-all sources: tools/ui-scripts/insert-component-wait-common.json
# Insert Component without a wait before its dialog (mitcad#6373, cloud
# report 2398), through the real UI in the Floating layout, with the shared
# input script tools/ui-scripts/insert-component-wait.mitcad-ui (also run
# by tools/ui-windows-insert-component-wait-test.ps1): a design of two
# sketches chosen in the project picker, and dropped from the Projects
# panel while a job computes the model, both while the project's own read
# is held. The dialog comes with the read still held and without the
# design evaluated, and the drop says what it waits for.
#
# The designs are the reporter's two where the private test files have them
# (MITCAD_MITCAD_REPORTED, cloud-2398/, the archive 062f94aa; never
# committed), else two synthetic ones like them.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh).
# Usage: tools/ui-insert-component-wait-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-insert-component-wait.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }

cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; exit 1; }
}

content_id() {
  sha256sum "$1" | cut -c1-8
}

export MITCAD_PROJECTS_DIR=$work/projects
project=$MITCAD_PROJECTS_DIR/Rain
mkdir -p "$project" "$work/unpacked"

# The reporter's designs: ddab5d07 is inserted into c0806e0a.
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2398"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 062f94aa ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
    break
  fi
done
open=""
common=""
while IFS= read -r candidate; do
  case $(content_id "$candidate") in
  c0806e0a) open=$candidate ;;
  ddab5d07) common=$candidate ;;
  esac
done < <(find "$work/unpacked" -name '*.mitcad' | sort)
if [ -n "$open" ] && [ -n "$common" ]; then
  # Under their own names: the open one links the other already.
  cp "$open" "$common" "$project/"
  open=$project/$(basename "$open")
  common=$(basename "$common")
  echo "ok   the reported designs"
elif [ -d "$reported" ]; then
  # Never passed unseen when the filed archive is renamed or replaced.
  ui_fail "the test files' folder of the report does not hold the archive 062f94aa with its two designs"
  exit 1
else
  open=$project/open.mitcad
  common=common.mitcad
  cli run "$here/ui-scripts/insert-component-wait-open.json" --save "$open"
  cli run "$here/ui-scripts/insert-component-wait-common.json" --save "$project/$common"
  echo "ok   synthetic designs (no MITCAD_MITCAD_REPORTED/cloud-2398)"
fi
cli project create "$project" --author "Ada Tester <ada@example.invalid>"
echo "ok   the project Rain is made"

# The panel shown at the start, as for a user who turned it on.
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

# The file's name as a regular expression, without a backslash.
export MITCAD_TEST_COMMON=${common//./[.]}
export MITCAD_TEST_HOLD=$work/hold
export MITCAD_TEST_HOLD_SOURCE=$GIT_CONFIG_GLOBAL
export MITCAD_TEST_SLOW_PROJECT=Rain=$MITCAD_TEST_HOLD
export MITCAD_TEST_INPUT=$here/ui-scripts/insert-component-wait.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs --chrome=floating --open "$open"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  # A failed driver leaves the project's read held, and the application
  # ends only after it: let go, so that the failure is reported at once.
  if [ -e "$MITCAD_TEST_HOLD" ] && grep -q '^TestDriver: FAIL' "$UI_LOG"; then
    mv "$MITCAD_TEST_HOLD" "$work/let-go"
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "asked at once from the picker and after the drop, the project's read still running"
grep "^Insert Component read " "$UI_LOG" | sed "s/^/ok   /"
ui_finish 'UI insert component wait'
