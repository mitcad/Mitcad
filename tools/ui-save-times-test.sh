#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/files/MainWindowVersions.cpp app/web/MainWindowWeb.cpp
# check-all sources: core/model/src/file core/vcs/src/history.rs core/ffi/src/vcs.rs tools/cli
# check-all sources: tools/ui-scripts/start-page.json tools/ui-scripts/save-times.mitcad-ui
# What a Save of an assembly takes (mitcad#7379, cloud report #2580) through
# the real UI, the input script tools/ui-scripts/save-times.mitcad-ui: an
# assembly of 6 linked components and one of 40, each in a plain folder and
# in a project with versions, the same edit and Save twice in each. Prints
# the application's "Save times" lines, so that the check's log has the
# figures of every run; a time has no limit here. Checked: a version for
# each save in the project, both assemblies opened again by mitcad-cli with
# every component linked to its own file, unchanged.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-save-times-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v git > /dev/null || { echo "git is required (apt-get install git)" >&2; exit 2; }
# One design after the other in the one window.
ui_open_in_current_window

# The designs in the test's own data folder, which ui_cleanup removes.
work=$UI_DATA/save-times
export MITCAD_TEST_WORK=$work
export MITCAD_PROJECTS_DIR=$work/projects
loose=$work/loose
shop=$MITCAD_PROJECTS_DIR/Shop
mkdir -p "$loose/parts" "$shop"
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
save_cli() {
  "$cli" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; exit 1; }
}
# assembly <name> <count>: a design in each of the two folders that links
# the first <count> parts beside it, side by side.
assembly() {
  local number folder separator='['
  for number in $(seq 1 "$2"); do
    printf '%s{"cmd": "insert_component", "path": "parts/part-%02d.mitcad", "transform": {"translation": [%d, 0, 0]}}\n' \
      "$separator" "$number" "$((number * 50))"
    separator=','
  done > "$work/$1.json"
  echo ']' >> "$work/$1.json"
  for folder in "$loose" "$shop"; do
    (cd "$folder" && save_cli run "$work/$1.json" --save "$folder/$1.mitcad") || exit 1
  done
}
save_cli run "$here/ui-scripts/start-page.json" --save "$loose/parts/part-01.mitcad"
for number in $(seq 2 40); do
  cp "$loose/parts/part-01.mitcad" "$loose/parts/part-$(printf '%02d' "$number").mitcad" || ui_fail "the part $number"
done
cp -r "$loose/parts" "$shop/" || ui_fail "the project's parts"
assembly few 6
assembly many 40
save_cli project create "$shop" --author "Ada Tester <ada@example.invalid>"
echo "ok   the assemblies are made"

before=$(git -C "$shop" rev-list --count main)
export MITCAD_TEST_INPUT=$here/ui-scripts/save-times.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; exit 1; }
ui_expect_log 'TestDriver: done' "every save's times logged"
grep '^Save times ' "$UI_LOG"

added=$(($(git -C "$shop" rev-list --count main) - before))
[ "$added" -eq 4 ] || ui_fail "$added versions of the project's four saves"
[ -z "$(git -C "$shop" status --porcelain)" ] || ui_fail "a file of a save is in no version"
echo "ok   a version for each save in the project"

# links <design> <count>: opened again, that many components linked, each
# followed to its own file beside the design, whose bodies it has.
printf '[]\n' > "$work/open.json"
printf '{"query": "links"}\n' > "$work/links-query.json"
links() {
  save_cli run "$work/open.json" --open "$1" --keep-links --query "$work/links-query.json" "$work/links.json"
  python3 -I - "$work/links.json" "$(dirname "$1")" "$2" << 'EOF' || ui_fail "the links of $1"
import json
import os
import sys

links = json.load(open(sys.argv[1], encoding="utf-8"))["links"]
folder = os.path.realpath(sys.argv[2])
expected = {os.path.join(folder, "parts", f"part-{number:02d}.mitcad") for number in range(1, int(sys.argv[3]) + 1)}
found = {os.path.realpath(link["file"]) for link in links if link["file"]}
if found != expected or len(links) != len(expected):
    sys.exit(f"{len(links)} links, followed to {sorted(found)}")
if any(link["changed"] for link in links):
    sys.exit("a linked file is not the one the bodies are from")
EOF
}
for folder in "$loose" "$shop"; do
  links "$folder/few.mitcad" 6
  links "$folder/many.mitcad" 40
done
echo "ok   both assemblies open again with their links"
ui_finish 'UI Save: the times of small and large assemblies'
