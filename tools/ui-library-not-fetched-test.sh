#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudServiceAddress.cpp app/cloud/CloudCommunity.cpp
# check-all sources: core/cloud core/vcs core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/library-not-fetched-get.mitcad-ui
# check-all sources: tools/ui-scripts/library-not-fetched-check.mitcad-ui
# Components in This Design names the libraries it could not fetch
# (mitcad#6204) on Xvfb, against the stand-in for the service that
# mitcad-cli serves (cloud test-server, its library-versions scenario). The
# design has a component of a git library whose address does not answer, and
# two of a Community library. One start for each button:
#   1. Get Missing Libraries, nothing on this computer, the git library's
#      address an https:// one with no server: the Community library is got
#      after the sign-in, and one warning names the git library alone, with
#      the reason (tools/ui-scripts/library-not-fetched-get.mitcad-ui).
#   2. Check for Newer Versions, both libraries on this computer, MitCad
#      Cloud off, the git library's address a folder that is gone (the
#      installed git program fetches it, so that a fetch can hang until it
#      is cancelled): the cancelled fetch is not named, the failed one is,
#      each time with the Community library that was not asked for
#      (tools/ui-scripts/library-not-fetched-check.mitcad-ui).
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-library-not-fetched-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-library-not-fetched.XXXXXX")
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

echo "--- The designs, made with a library cache that has both libraries"
brackets=$work/brackets
made() { "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "$1 ${2:-} ${3:-} failed"; }; }
made "$CLI" library init "$brackets" --id test-brackets --name "Test brackets" --license MIT
made "$CLI" library add "$brackets" "$here/cli/tests/v1_boss.mitcad" --id boss-bracket --name "Boss bracket" \
  --category brackets
made git -C "$brackets" add -A
made git -C "$brackets" commit -q -m "Brackets"
made git -C "$brackets" tag v1.0.0
filled=$work/filled-cache
export MITCAD_LIBRARIES_DIR=$filled
made "$CLI" library fetch "$brackets"
for version in 1.0.0 1.1.0; do
  made "$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
    \"library\": \"example-bolts\", \"version\": \"$version\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}"
done
bolts=$SERVICE/libraries/example-bolts
cat > "$work/design.json" << JSON
[
  {"cmd": "insert_component", "library": {"id": "test-brackets", "url": "$brackets", "rev": "v1.0.0",
   "component": "boss-bracket"}},
  {"cmd": "insert_component", "library": {"id": "example-bolts", "url": "$bolts", "rev": "v1.0.0",
   "component": "hex-bolt"}},
  {"cmd": "insert_component", "library": {"id": "example-bolts", "url": "$bolts", "rev": "v1.1.0",
   "component": "hex-bolt"}}
]
JSON
made "$CLI" run "$work/design.json" --save "$work/folder.mitcad"
# The same design with the git library at an address without a server (port
# 9, discard, has none), and the folder of the first one gone.
silent=https://127.0.0.1:9/test-brackets
sed "s|\"$brackets\"|\"$silent\"|g" "$work/folder.mitcad" > "$work/server.mitcad"
grep -qF "\"$silent\"" "$work/server.mitcad" || ui_fail "the design does not name the git library's address"
mv "$brackets" "$work/brackets-moved"
echo "ok   the designs, the git library's addresses without an answer"

# The driver's steps in $1 to their end.
run_steps() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  shift
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the steps"
  grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
}

export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries
export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work
ui_start_display

echo "--- 1. Get Missing Libraries"
export MITCAD_LIBRARIES_DIR=$work/empty-cache
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_GIT_LIBRARY=$silent
run_steps library-not-fetched-get.mitcad-ui --open "$work/server.mitcad"

echo "--- 2. Check for Newer Versions, MitCad Cloud off"
# The first fetch of the git library hangs, as one from a server that does
# not answer, until it is cancelled; every other run is git's own.
git_program=$(command -v git)
cat > "$work/slow-git" << SCRIPT
#!/usr/bin/env bash
case " \$* " in
*" fetch "*" $brackets "*)
  if [ ! -e "$work/hung" ]; then
    : > "$work/hung"
    exec sleep 60
  fi
  ;;
esac
exec "$git_program" "\$@"
SCRIPT
chmod +x "$work/slow-git"
export MITCAD_GIT=$work/slow-git
export MITCAD_LIBRARIES_DIR=$filled
export MITCAD_TEST_CLOUD_ENABLED=0
export MITCAD_TEST_GIT_LIBRARY=$brackets
run_steps library-not-fetched-check.mitcad-ui --open "$work/folder.mitcad"

ui_finish "UI libraries not fetched test"
