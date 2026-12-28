#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build/BuildLists.cpp app/build/ProjectBom.cpp app/files/MainWindowProjectBom.cpp
# check-all sources: core/model/src/document/bom.rs core/model/src/document/bom_parts.rs
# check-all sources: core/model-api/src/libraries.rs core/vcs/src/projects/part_numbers.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli tools/ui-scripts/library-part-numbers.mitcad-ui
# check-all sources: tools/ui-scripts/library-part-numbers-library.json
# check-all sources: tools/ui-scripts/library-part-numbers-valve.json
# Equal library parts have one part number (mitcad#7323) through the real UI,
# by the steps of tools/ui-scripts/library-part-numbers.mitcad-ui, with a
# library of one ball valve that keeps its components (a joint) and a
# project Bench that numbers its parts, both made here by mitcad-cli with no
# network: a valve inserted before and one after a save are one row with one
# number and the quantity 2; Assign Missing Part Numbers numbers the row of
# two valves of a design that is not open, and the number is not named as
# given to more than one part. The saved files have the numbers on both
# valves.
#
# git's configuration and HOME are the test's own; the project is outside
# the checkout (a folder inside a git repository is a project "inside" it).
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-part-numbers-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
# In the run's own data folder, which ui_cleanup takes away.
work=$UI_DATA/library-part-numbers
bench=$work/projects/Bench
export HOME=$work/home
mkdir -p "$HOME" "$bench" "$work/valves/valves"
export GIT_CONFIG_GLOBAL=$work/gitconfig GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects MITCAD_LIBRARIES_DIR=$work/cache
made() { "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "$1 ${2:-} ${3:-} failed"; exit 1; }; }

# The library of the valve.
export VALVES=$work/valves
cp "$here/ui-scripts/library-part-numbers-library.json" "$VALVES/mitcad-library.json"
printf 'CC0-1.0\n' > "$VALVES/LICENSE"
made "$cli" run "$here/ui-scripts/library-part-numbers-valve.json" --save "$VALVES/valves/valve.mitcad"
made "$cli" library check "$VALVES"
made git -C "$VALVES" init -q
made git -C "$VALVES" add -A
made git -C "$VALVES" commit -q -m "Valves"
made git -C "$VALVES" tag v1.0.0
made "$cli" library fetch "$VALVES"

# The project: an empty design and one of two equal valves.
printf '[]\n' > "$work/empty.json"
insert="{\"cmd\": \"insert_component\", \"library\": {\"id\": \"test-valves\", \"url\": \"$VALVES\", \"rev\": \"v1.0.0\", \"component\": \"valve\"}"
printf '[%s},\n %s, "transform": {"translation": [0, 100, 0]}}]\n' "$insert" "$insert" > "$work/pair.json"
made "$cli" run "$work/empty.json" --save "$bench/assembly.mitcad"
made "$cli" run "$work/pair.json" --save "$bench/pair.mitcad"
made "$cli" project create "$bench" --author "Ada Tester <ada@example.invalid>"
made "$cli" project settings "$bench" --author "Ada Tester <ada@example.invalid>" \
  --set '{"shared": {"part_numbering": {"prefix": "P-", "digits": 4}}}'
echo "ok   the library and the project are made"

export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/library-part-numbers.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$bench/assembly.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail 'a step failed'
fi
ui_expect_log 'TestDriver: done' 'one number for equal library parts'

# The files: three numbers in each, each on two owners.
for design in assembly pair; do
  python3 -I - "$bench/$design.mitcad" << 'PY' || ui_fail "$design.mitcad does not have each number on two owners"
import collections
import json
import sys

with open(sys.argv[1], encoding="utf-8") as file:
    design = json.load(file)
numbers = collections.Counter(
    prop["value"]
    for owner in design["properties"]
    for group in owner["sets"]
    if group["name"] == "Identity"
    for prop in group["properties"]
    if prop["key"] == "Part number"
)
print(dict(numbers))
sys.exit(0 if len(numbers) == 3 and set(numbers.values()) == {2} else 1)
PY
  echo "ok   $design.mitcad: each number on both valves' parts"
done
ui_finish 'UI part numbers of equal library parts'
