#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud app/library/PartPicker.cpp core/cloud core/vcs core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/ui-scripts/subscriber-library.mitcad-ui tools/ui-subscriber-library-lib.sh
# MitCad's Pro and Enterprise libraries in Insert from Library (mitcad#6093,
# mitcad#7159) on macOS, as tools/ui-subscriber-library-test.sh on Linux: the
# shared steps tools/ui-scripts/subscriber-library.mitcad-ui against the
# stand-in for the service that mitcad-cli serves (cloud test-server
# --scenario subscriber-libraries), with a Pro library on this computer:
# Show Pro and Enterprise libraries cleared takes it out of the list with the
# catalog's, selected brings it back without a download; a part of it in the
# design gets another size meanwhile; MitCad Cloud's switch off lists it as
# any other. The Linux test also runs Update signed out.
#
# Usage: tools/ui-macos-subscriber-library-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
. "$here/ui-subscriber-library-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-subscriber-library-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
# Outside any git checkout (mitcad#1574).
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-subscriber-library.XXXXXX")
answering=""
trap '[ -n "$answering" ] && kill "$answering" 2> /dev/null; subscriber_service_stop; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Mac Tester\n\temail = mac@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries

subscriber_service_start "$cli" "$work" || { echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
subscriber_library_kept "$cli" "$work" "$MITCAD_LIBRARIES_DIR" ||
  { echo 'FAIL: precision-pins 1.0.0 was not got' >&2; exit 1; }

# What the steps wait for, while ui_run_app runs them.
(while subscriber_steps_answered "$work"; do sleep 0.2; done) &
answering=$!
export MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_WORK=$work MITCAD_THUMBNAIL_DIR=$work/thumbnails \
  MITCAD_TEST_INPUT=$here/ui-scripts/subscriber-library.mitcad-ui \
  ui_run_app subscriber-library --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Part picker group Fasteners/Pins has none of the parts: All components$' 'the check box takes the group away'
ui_expect_log '^Part picker group Favorites: 1 parts, first precision-pins/dowel-pin$' 'the starred component is back with it'
ui_expect_log '^Updated library parts: .*: size M10x20 -> M10x30' 'another size of a component that is not listed'
ui_expect_log '^Library browser: Pro and Enterprise libraries hidden$' "MitCad Cloud's switch off"
ui_expect_log '^TestDriver: done' 'the shared steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Pro and Enterprise libraries'
