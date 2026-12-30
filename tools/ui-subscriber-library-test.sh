#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudCommunity.cpp app/cloud/CommunityCatalogue.cpp
# check-all sources: app/library/PartGridLook.cpp app/library/PartPicker.cpp app/library/OptionChooser.cpp
# check-all sources: core/cloud core/vcs core/ffi/src/cloud.rs tools/cli tools/ui-scripts/subscriber-library.mitcad-ui
# check-all sources: tools/ui-scripts/subscriber-library-update.mitcad-ui tools/ui-subscriber-library-lib.sh
# A library for Pro subscribers that is on this computer, without a
# subscription (mitcad#6093), on Xvfb against the stand-in for the service
# that mitcad-cli serves (cloud test-server, its subscriber-libraries
# scenario), by the steps tools/ui-scripts/subscriber-library.mitcad-ui: the
# version on this computer is chosen and inserted, signed out; the newer one
# says that it needs a subscription in the Version row, and Download on it and
# Components in This Design say the same, getting nothing; with a
# subscription the tile shows the newer version's picture (mitcad#6793).
# Before that the check box Show Pro and Enterprise libraries and the badges
# on the tiles: cleared, it takes the library on this computer out of the list
# too, and selected it brings it back without a download, while a part of it
# in the design gets another size (mitcad#7159);
# last MitCad Cloud's switch turned off while the application runs, which
# takes the check box, the badges and the words away and lists the version
# on this computer; and a catalog of more than one page (mitcad#6700): its
# groups in the tree at once with the check box, whichever group is shown,
# and their components when they are opened.
# A second run, started signed out (subscriber-library-update.mitcad-ui,
# mitcad#6917), with a library for everybody beside it on this computer, both
# with a newer version: Update asks to sign in once for both, then downloads
# the open one and names the other with the subscription it needs.
#
# The tiles say MitCad under the components of MitCad's own libraries and
# Community under another's (mitcad#7305).
#
# UI_PICTURES=<folder> keeps the pictures of those tiles and of that report
# (tools/ui-library-download-look.sh).
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-subscriber-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-subscriber-library-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-subscriber-library.XXXXXX")
trap 'subscriber_service_stop; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
export XDG_CACHE_HOME=$work/cache-home
mkdir -p "$HOME" "$XDG_CACHE_HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries

echo "--- The stand-in service"
subscriber_service_start "$CLI" "$work" || ui_fail "the stand-in service did not start"
echo "ok   the stand-in service at $SERVICE"

echo "--- precision-pins 1.0.0 in the library cache, as got during a subscription"
subscriber_library_kept "$CLI" "$work" "$MITCAD_LIBRARIES_DIR" || ui_fail "precision-pins 1.0.0 was not got"
echo "ok   precision-pins 1.0.0 on this computer, 1.1.0 for Pro subscribers in the service"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/subscriber-library.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  subscriber_steps_answered "$work" || ui_fail "the stand-in did not do what the steps asked for"
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
# Step 6: the tree's first groups after the check box, before any page. The
# grid shows metric components (Units, mitcad#7713), and how many of those to
# come are metric nobody knows yet: no number, and not the service's.
at_once=$(sed 's/\r$//' "$UI_LOG" | awk '/Library browser: Pro and Enterprise libraries listed$/ { found = ""; on = 1; next }
  /Library browser: [0-9]+ Community components$/ { on = 0 }
  on && found == "" && /Part picker groups: / { found = $0 }
  END { print found }')
case "$at_once" in
  *"Lifting (...), Motors (...), Workshop (50)"*) echo "ok   the check box brings the closed groups at once" ;;
  *) ui_fail "the check box did not bring the closed groups before the catalog's answer: $at_once" ;;
esac
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

echo "--- Update, signed out: example-bolts 1.0.0 on this computer too, 1.1.0 in the service"
"$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
  \"library\": \"example-bolts\", \"version\": \"1.0.0\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}" \
  > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "example-bolts 1.0.0 was not got"; }
subscriber_control library-newer '{"library": "example-bolts", "version": "1.1.0", "width": 200}'
MITCAD_TEST_INPUT=$here/ui-scripts/subscriber-library-update.mitcad-ui ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "Update: the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "Update: the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "Update's steps"
# Two presses of Update, each with two libraries: two questions.
asked=$(grep -c '^Library browser update: a newer version needs a sign-in$' "$UI_LOG")
[ "$asked" = 2 ] || ui_fail "the sign-in was asked for $asked times in two updates of two libraries"
echo "ok   the sign-in asked for once in each update"
"$CLI" library list --libraries "$MITCAD_LIBRARIES_DIR" --json > "$work/list.json" 2> "$work/list.log" ||
  { cat "$work/list.log" >&2; ui_fail "the library cache was not listed"; }
python3 -I -c '
import json, sys
found = {}
def walk(node):
    if isinstance(node, dict):
        if "versions" in node and "url" in node:
            found[node["url"].rsplit("/", 1)[-1]] = sorted(v.get("label", "") for v in node["versions"])
        for value in node.values():
            walk(value)
    elif isinstance(node, list):
        for value in node:
            walk(value)
walk(json.load(open(sys.argv[1], encoding="utf-8")))
wanted = {"example-bolts": ["v1.0.0", "v1.1.0"], "precision-pins": ["v1.0.0"]}
sys.exit(0 if found == wanted else f"the library cache holds {found}")' "$work/list.json" ||
  ui_fail "Update did not download example-bolts 1.1.0 alone"
echo "ok   example-bolts 1.1.0 downloaded, precision-pins 1.1.0 not"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
if [ -n "${UI_PICTURES:-}" ]; then
  mkdir -p "$UI_PICTURES"
  cp "$work/look-needs.png" "$UI_PICTURES/update-report-needs.png"
  cp "$work/look-official.png" "$UI_PICTURES/official.png"
fi

ui_finish "UI subscriber library test"
