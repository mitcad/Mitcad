#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The whole command walk in one start of MitCad (ui_command_walk all,
# tools/ui-command-walk-lib.sh): tools/ui-scripts/command-walk.mitcad-ui as
# Windows and macOS run it, and the refresh of app/translations/lookups.tsv
# from its lookups, failing when that list changed (the list written, to be
# committed; docs/translations.md, "The lookup check"). Not a UI test of
# check-all's (its name does not end in -test.sh): check-all runs the walk
# in parts, tools/ui-command-walk-<part>-test.sh (mitcad#4802), and
# refreshes the list from all of them. Run it by hand to refresh the list.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-command-walk.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-command-walk-lib.sh"
ui_command_walk all
