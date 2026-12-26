#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/projects app/cloud app/files/MainWindowDesignCopy.cpp core/cloud core/ffi/src/cloud.rs
# check-all sources: core/model/src/file core/model-leaves/src/file core/model/src/document/link_copies.rs tools/cli
# check-all sources: tools/ui-scripts/projects-duplicate-cloud.mitcad-ui
# Duplicate Design… of the Projects panel into a MitCad Cloud project
# (mitcad#6383) against the stand-in for the service that mitcad-cli serves
# (cloud test-server), on Xvfb, by the steps
# tools/ui-scripts/projects-duplicate-cloud.mitcad-ui: an assembly of a
# Local project copied into the window's own MitCad Cloud project, with the
# design it links brought along, and into one that is not the window's, its
# components keeping their saved bodies. Then the stand-in has every copy,
# one version each, the first copy's link is followed in the working copy,
# and the Local project is unchanged.
#
# git's configuration and HOME are the test's own; the projects are outside
# the checkout (a folder inside a git repository is a project "inside" it,
# mitcad#1574).
# Usage: tools/ui-projects-duplicate-cloud-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-projects-duplicate-cloud.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
mkdir -p "$HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"

cli() {
  "$CLI" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log" >&2; ui_fail "mitcad-cli $*"; }
}

echo "--- The Local project Shop: an assembly that links parts/bracket"
SHOP=$work/Shop
mkdir -p "$SHOP/parts"
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 20, "height": 5, "operation": "new_body"}}]' > "$work/block.json"
printf '[{"cmd": "insert_component", "path": "parts/bracket.mitcad"}]\n' > "$work/assembly.json"
printf '[{"expect": {"bodies": 1, "world_volume": 1000}}]\n' > "$work/check.json"
printf '{"query": "links"}\n' > "$work/links-query.json"
cli run "$work/block.json" --save "$SHOP/parts/bracket.mitcad"
(cd "$SHOP" && cli run "$work/assembly.json" --save "$SHOP/assembly.mitcad") || exit 1
cli project create "$SHOP" --author "Ada Tester <ada@example.invalid>"
before=$(git -C "$SHOP" rev-parse HEAD)
echo "ok   the project is made"

echo "--- The stand-in service"
"$CLI" cloud test-server --address-file "$work/address" > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/projects-duplicate-cloud.mitcad-ui
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\npanel=true\npanelTopBar=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating --open "$SHOP/assembly.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

echo "--- What the service and the working copy have"
curl -s -X POST "$SERVICE/fake/state" > "$work/state.json"
python3 -I - "$work/state.json" << 'EOF' || ui_fail "the stand-in does not have the copies"
import json
import sys

files = json.load(open(sys.argv[1], encoding="utf-8"))["files"]
copies = {f["path"].split("/Gearbox/", 1)[1]: f["versions"] for f in files if "/Gearbox/" in f["path"]}
for name in ("assembly 2.mitcad", "parts/bracket.mitcad", "spare.mitcad"):
    if copies.get(name) != 1:
        sys.exit(f"{name} has {copies.get(name)} versions, expected 1; the project has {sorted(copies)}")
EOF
echo "ok   every copy uploaded, one version each"
GEARBOX=$(sed -n 's/^Cloud: opening Gearbox into //p' "$UI_LOG" | tail -1)
[ -f "$GEARBOX/assembly 2.mitcad" ] || ui_fail "no working copy with the design in '$GEARBOX'"
cli run "$work/check.json" --open "$GEARBOX/assembly 2.mitcad" --keep-links \
  --query "$work/links-query.json" "$work/links.json"
python3 -I - "$work/links.json" "$GEARBOX/parts/bracket.mitcad" << 'EOF' || ui_fail "the copy's link is not followed"
import json
import os
import sys

[link] = json.load(open(sys.argv[1], encoding="utf-8"))["links"]
if link["path"] != "parts/bracket.mitcad" or link["changed"] or os.path.normpath(link["file"] or "-") != sys.argv[2]:
    sys.exit(f"the link is {link}")
EOF
echo "ok   the copy links the bracket in its own project"
[ "$(git -C "$SHOP" rev-parse HEAD)" = "$before" ] || ui_fail "the Local project has a new version"
[ -z "$(git -C "$SHOP" status --porcelain)" ] || ui_fail "the Local project changed"
echo "ok   the Local project is unchanged"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Duplicate Design into MitCad Cloud test"
