#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/browser/ReplaceComponentDialog.cpp
# check-all sources: core/model-api/src/components.rs core/model-build/src/part_swap.rs core/model-build/src/cut_list.rs
# check-all sources: app/build/BuildLists.cpp app/framework/TestDriver.cpp tools/cli tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/build-replace-profile.mitcad-ui tools/ui-scripts/build-replace-profile.json
# check-all sources: tools/ui-scripts/build-replace-profile-part.json tools/ui-scripts/build-replace-profile-library.json
# check-all sources: tools/cli/tests/build_part_swap.mitcad
# Replace Component on a placed profile (mitcad#7465) through the real UI:
# the shared input script tools/ui-scripts/build-replace-profile.mitcad-ui
# (it says what it does; also run on Windows,
# app.ui-windows-build-replace-profile, and macOS,
# app.ui-macos-build-replace-profile) on two synthetic slot profiles, with a
# component library of a wider one that tools/ui-wood-lib.sh makes with
# mitcad-cli and fetches from a local git repository.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-replace-profile-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test build-replace-profile "a profile replaced by a library's in its place, and in the cut list"
