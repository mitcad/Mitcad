#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/LibraryDialogs.hpp app/files/Libraries.cpp
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudLibraryData.hpp
# check-all sources: core/cloud/src/libraries.rs core/cloud/src/fake/world/libraries.rs core/vcs/src/library tools/cli
# check-all sources: tools/ui-scripts/library-needs-mitcad.mitcad-ui
# Libraries and versions for a newer MitCad (mitcad#7272), on Xvfb, by the
# steps tools/ui-scripts/library-needs-mitcad.mitcad-ui: Insert from Library
# shows a library that needs a newer MitCad with its components, says so in
# words and has Insert (Download) off with that as its tip; of a library with
# an older version that works, that version is offered and inserted; Update
# leaves it; Library Sources and Components in This Design say what the newer
# version waits for. Of the stand-in for MitCad Cloud (mitcad-cli cloud
# test-server) and of folders alike.
#
# Two starts, which show both layouts, both color schemes and two languages:
# Floating, light, English, and Docked, dark, Finnish. The words of a language
# are read from its catalog (app/translations); a text it does not have yet is
# shown in English.
#
# UI_PICTURES=<folder> keeps the pictures: <layout>-only-newer.png (a
# Community library, Download off), <layout>-folder-only-newer.png (Insert
# off), <layout>-older.png (the older version offered), <layout>-update.png
# (Update's report), <layout>-sources.png (Library Sources) and
# <layout>-design.png (Components in This Design). What to look for: the
# reason whole and readable under the component's name, the button grey, the
# library's row in Library Sources with the sentence wrapped under its name.
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-library-needs-mitcad-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-library-needs-mitcad.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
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
made() { "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "$1 ${2:-} ${3:-} failed"; }; }

echo "--- The stand-in service: a newer version, and a library, for MitCad 999.0.0"
"$CLI" cloud test-server --address-file "$work/address" --scenario library-versions > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
control() {
  curl -sf -o /dev/null -H 'Content-Type: application/json' -d "$2" "$SERVICE/fake/$1" ||
    ui_fail "the stand-in's control $1 failed"
}
control library-newer '{"library": "example-bolts", "version": "1.2.0", "min_mitcad": "999.0.0"}'
control library-add '{"manifest": {"format": "mitcad-library", "version": 1, "id": "next-parts",
  "name": "Next parts", "license": "MIT", "library_version": "1.0.0", "min_mitcad": "999.0.0",
  "categories": [{"id": "clips", "name": "Clips"}],
  "components": [{"id": "next-clip", "path": "parts/next-clip.mitcad", "name": "Next clip", "category": "clips"}]},
  "design": {}}'
echo "ok   the stand-in service at $SERVICE"

echo "--- Two folders: one whose version 1.0.0 works here, one without such a version"
needs_newer() {
  python3 -I -c '
import json, sys
path = sys.argv[1] + "/mitcad-library.json"
with open(path, encoding="utf-8") as file:
    manifest = json.load(file)
manifest["min_mitcad"] = "999.0.0"
with open(path, "w", encoding="utf-8") as file:
    json.dump(manifest, file, indent=2)' "$1" || ui_fail "the manifest of $1 was not written"
}
version() {
  made git -C "$1" add -A
  made git -C "$1" commit -q -m "$2"
  made git -C "$1" tag "$2"
}
brackets=$work/shop-brackets
plates=$work/later-plates
made "$CLI" library init "$brackets" --id shop-brackets --name "Shop brackets" --license MIT
made "$CLI" library add "$brackets" "$here/cli/tests/v1_boss.mitcad" --id corner-bracket --name "Corner bracket" \
  --category brackets
version "$brackets" v1.0.0
needs_newer "$brackets"
version "$brackets" v2.0.0
made "$CLI" library init "$plates" --id later-plates --name "Later plates" --license MIT
made "$CLI" library add "$plates" "$here/cli/tests/v1_boss.mitcad" --id floor-plate --name "Floor plate" \
  --category plates
needs_newer "$plates"
version "$plates" v1.0.0
made "$CLI" library fetch "$brackets"
made "$CLI" library fetch "$plates"
echo "ok   Shop brackets and Later plates fetched"

# words LANGUAGE: the variables of the script's texts in that language.
words() {
  python3 -I -c '
import shlex, sys
import xml.etree.ElementTree as ET
said = {}
if sys.argv[1] != "en":
    for context in ET.parse(sys.argv[2]).getroot().iter("context"):
        for message in context.iter("message"):
            translation = message.find("translation")
            if translation is not None and translation.text:
                said[context.findtext("name"), message.findtext("source")] = translation.text
def say(context, source, *values):
    text = said.get((context if context == "QObject" else "mitcad::" + context, source), source)
    for at, value in enumerate(values, 1):
        text = text.replace(f"%{at}", value)
    return text
needs = "%1 needs MitCad %2 or newer."
newer = "A newer version of %1 needs MitCad %2 or newer."
if sys.argv[1] != "en" and ("mitcad::MainWindow", needs) not in said:
    sys.exit("the catalog does not have: " + needs)
for name, text in {
    "INSERT_TITLE": say("LibraryBrowser", "Insert from Library"), "UPDATE_TITLE": say("LibraryBrowser", "Update"),
    "SOURCES_TITLE": say("LibrariesDialog", "Library Sources"),
    "DESIGN_TITLE": say("LibraryPartsDialog", "Components in This Design"),
    "PLACE_TITLE": say("QObject", "Place Component"),
    "NEXT_NEEDS": say("MainWindow", needs, "Next parts", "999.0.0"),
    "PLATES_NEEDS": say("MainWindow", needs, "Later plates", "999.0.0"),
    "BOLTS_NEWER": say("cloudlibrary", newer, "Example bolts", "999.0.0"),
    "BRACKETS_NEWER": say("cloudlibrary", newer, "Shop brackets", "999.0.0"),
}.items():
    print(f"export MITCAD_TEST_{name}={shlex.quote(text)}")' "$1" "$here/../app/translations/mitcad_$1.ts"
}

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_BRACKETS=$brackets
export MITCAD_TEST_PLATES=$plates
export MITCAD_TEST_SOURCES="[{\"autoUpdate\":false,\"enabled\":true,\"url\":\"$brackets\"},{\"autoUpdate\":false,\"enabled\":true,\"url\":\"$plates\"}]"
export MITCAD_TEST_INPUT=$here/ui-scripts/library-needs-mitcad.mitcad-ui
# Qt's generic platform theme has no dark scheme, GTK's has.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME

# run LAYOUT SCHEME LANGUAGE
run() {
  echo "--- $1, $2, $3"
  local said
  said=$(words "$3") || ui_fail "the words of $3 were not read"
  eval "$said"
  export MITCAD_TEST_COLOR_SCHEME=$2
  export MITCAD_TEST_WORK=$work/$1
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" "--language=$3"
  for _ in $(seq 1 225); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1: the driver timed out"
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "$1: the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the steps"
  if [ -n "${UI_PICTURES:-}" ]; then
    mkdir -p "$UI_PICTURES"
    for picture in "$MITCAD_TEST_WORK"/*.png; do
      cp "$picture" "$UI_PICTURES/$1-${picture##*/}"
    done
  fi
}
ui_start_display
run floating light en
if ui_layout_part docked; then
  run docked dark fi
  cmp -s "$work/floating/only-newer.png" "$work/docked/only-newer.png" &&
    ui_fail "the light and the dark window are the same picture"

  echo "--- Nothing for a newer MitCad was downloaded"
  "$CLI" library list --libraries "$MITCAD_LIBRARIES_DIR" --json > "$work/list.json" 2> "$work/list.log" ||
    { cat "$work/list.log" >&2; ui_fail "the library cache was not listed"; }
  for library in next-parts example-bolts; do
    grep -q "/libraries/$library\"" "$work/list.json" && ui_fail "$library was downloaded"
  done
  echo "ok   no Community library in the library cache"
fi

ui_finish "UI library needs a newer MitCad test"
