#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp app/library/OptionChooser.cpp
# check-all sources: app/library/PartFilters.cpp app/library/PartPicker.cpp
# check-all sources: app/cloud/MainWindowCloudLinks.cpp app/cloud/CloudLinkData.cpp app/cloud/CloudLibraryData.cpp
# check-all sources: core/cloud core/ffi/src/cloud.rs tools/cli tools/ui-scripts/library-link.mitcad-ui
# The web page's insert links (mitcad#6182) on Xvfb, against the stand-in
# for the service that mitcad-cli serves (cloud test-server, its
# library-versions scenario: example-bolts approved at 1.0.0 and at the
# newer 1.1.0; and a library example-spacers whose Spacer has a table of
# sizes, added with its control /fake/library-add), by the steps
# tools/ui-scripts/library-link.mitcad-ui: MitCad started with the linked
# form of a link to the older version, from the Start page without a
# design; Insert from Library opens on the Hex bolt at 1.0.0 with nothing
# fetched; Download gets it, Insert places it; a link to it again chooses 1.0.0 on
# this computer; the copy form with a size opens on the Spacer, whose size
# is chosen once its library is here, and places a copy; a link to the Hex
# bolt past a kept Supplier filter that hides it; a version the
# service does not have, and a hostile link, are refused in words.
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-library-link-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-library-link.XXXXXX")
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
# The library cache: the test's own, empty.
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries

echo "--- The stand-in service"
"$CLI" cloud test-server --address-file "$work/address" --scenario library-versions > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

# The Spacer: a closed table of two sizes, named as people write them.
cat > "$work/spacer.json" << 'JSON'
[
  {"cmd": "add_parameter", "name": "Size", "expression": "'M5 × 8'"},
  {"cmd": "add_parameter", "name": "H", "expression": "8 mm"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 20, "width": 20,
    "height": "H", "operation": "new_body"}},
  {"cmd": "set_configurations", "configurations": {"options": ["Size"], "closed": true, "parameters": ["H"],
    "default": "M5 × 8",
    "rows": [{"name": "M5 × 8", "values": {"Size": "'M5 × 8'", "H": "8 mm"}},
             {"name": "M5 × 16", "values": {"Size": "'M5 × 16'", "H": "16 mm"}}]}}
]
JSON
"$CLI" run "$work/spacer.json" --save "$work/spacer.mitcad" > "$work/make.log" 2>&1 ||
  { cat "$work/make.log" >&2; ui_fail "the Spacer was not made"; }
python3 -I - "$work/spacer.mitcad" > "$work/library.json" << 'PY' || ui_fail "the Spacer's library was not made"
import json
import sys

with open(sys.argv[1], encoding="utf-8") as design:
    spacer = json.load(design)
manifest = {
    "format": "mitcad-library", "version": 1, "id": "example-spacers", "name": "Example spacers",
    "license": "MIT", "library_version": "1.0.0",
    "categories": [{"id": "spacers", "name": "Spacers"}],
    "components": [{"id": "spacer", "path": "spacers/spacer.mitcad", "name": "Spacer", "category": "spacers",
                    # Inch and Japanese, which the grid hides in millimetres (mitcad#7713) and in
                    # Europe (mitcad#7833): a link shows it all the same.
                    "unit_system": "inch", "standards_regions": ["japan"],
                    # For the Supplier filter, which then hides the Hex bolt.
                    "supplier": "Acme"}],
}
json.dump({"manifest": manifest, "design": spacer}, sys.stdout)
PY
curl -s -X POST -H 'Content-Type: application/json' --data-binary "@$work/library.json" \
  "$SERVICE/fake/library-add" > "$work/added.log"
grep -q '"library":"example-spacers"' "$work/added.log" ||
  { cat "$work/added.log" >&2; ui_fail "the stand-in did not take the Spacer's library"; }
echo "ok   the Spacer with two sizes in the Community library"

# The links as the web page writes them: Insert, and Insert as a copy with
# the size chosen there.
bolt="mitcad://library/insert?library=example-bolts&version=1.0.0&component=hex-bolt"
spacer="mitcad://library/insert?library=example-spacers&version=1.0.0&component=spacer"
export MITCAD_LINK_BOLT=$bolt
export MITCAD_LINK_SPACER="$spacer&row=M5+%C3%97+16&copy=1"
export MITCAD_LINK_NO_VERSION="mitcad://library/insert?library=example-bolts&version=9.9.9&component=hex-bolt"
export MITCAD_LINK_HOSTILE="$bolt&host=127.0.0.1"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_INPUT=$here/ui-scripts/library-link.mitcad-ui
export MITCAD_STANDARDS_REGION=europe
# From the Start page, as MitCad starts for a link clicked on the web.
export MITCAD_START_PAGE=1
ui_start_display
ui_start_app --ui=qt --no-mcp -- "$MITCAD_LINK_BOLT"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
ui_expect_log 'Library browser opened from a link: example-bolts/hex-bolt version 1.0.0, size -, linked' \
  "the web's Insert opened Insert from Library at the link's version"
ui_expect_log 'Library browser opened from a link: example-spacers/spacer version 1.0.0, size M5 × 16, copy' \
  "the web's Insert as a copy opened it with the size and Copy"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI insert links of the Community library test"
