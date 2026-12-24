#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials app/files/Libraries.cpp app/files/RemoteTask.cpp app/cloud/MainWindowCloudTutorials.cpp
# check-all sources: core/vcs/src/library core/vcs/src/remote tools/cli docs/examples/tutorials
# check-all sources: tools/ui-scripts/tutorial-sources-not-fetched.mitcad-ui
# The Start page's tutorials say what a fetch of their sources could not
# bring (mitcad#6358), on Xvfb, in one start. The sources are folders, which
# the installed git program fetches: the example tutorials, one that is gone,
# and three that hold no tutorials (a parts library, a repository of notes, a
# tutorials repository that is still empty). The steps
# (tools/ui-scripts/tutorial-sources-not-fetched.mitcad-ui):
#   1. Update, the first fetch of the gone source hanging until it is
#      canceled: no note.
#   2. Update again, the fetch failing: the note names that source with the
#      reason.
#   3. Update with the sources that hold no tutorials: the note says so,
#      apart from the one that could not be fetched.
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-tutorial-sources-not-fetched-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-tutorial-sources.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
export XDG_CACHE_HOME=$work/cache-home
mkdir -p "$HOME" "$XDG_CACHE_HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"

echo "--- The sources"
made() { "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "$1 ${2:-} ${3:-} failed"; }; }
committed() {
  [ -d "$1/.git" ] || made git init -q "$1"
  made git -C "$1" add -A
  made git -C "$1" commit -q -m "First version"
}
course=$work/example-course
made cp -R "$here/../docs/examples/tutorials" "$course"
committed "$course"
parts=$work/parts-library
made "$CLI" library init "$parts" --id test-brackets --name "Test brackets" --license MIT
committed "$parts"
notes=$work/plain-notes
mkdir "$notes"
echo "Notes, no tutorials." > "$notes/README.md"
committed "$notes"
empty=$work/empty-course
mkdir "$empty"
echo '{"format": "mitcad-tutorials", "version": 1, "name": "Coming soon"}' > "$empty/mitcad-tutorials.json"
committed "$empty"
gone=$work/gone-course
echo "ok   the sources, one of them a folder that is not there"

# The first fetch of the gone source hangs, as one from a server that does
# not answer, until it is canceled; every other run is git's own.
git_program=$(command -v git)
cat > "$work/slow-git" << SCRIPT
#!/usr/bin/env bash
case " \$* " in
*" clone "*" $gone "*)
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
export MITCAD_LIBRARIES_DIR=$work/fetched
export MITCAD_TUTORIALS_DIR=$work/installed
export MITCAD_TEST_CLOUD_ENABLED=0
export MITCAD_TEST_HUNG=$work/hung
export MITCAD_TEST_GONE=$gone
export MITCAD_TEST_SOURCES_COURSE="[\"$course\"]"
export MITCAD_TEST_SOURCES_GONE="[\"$gone\", \"$course\"]"
export MITCAD_TEST_SOURCES_ALL="[\"$course\", \"$gone\", \"$parts\", \"$notes\", \"$empty\"]"
export MITCAD_TEST_INPUT=$here/ui-scripts/tutorial-sources-not-fetched.mitcad-ui

echo "--- Update: a fetch canceled, one failing, sources without tutorials"
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

ui_finish "UI tutorial sources not fetched test"
