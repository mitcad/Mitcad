#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The Print Appearance card (mitcad#6169): a one-off visual check, not a
# recurring test (its name is not ui-*-test.sh, so no check picks it up).
# The steps of tools/ui-print-appearance-test.sh in the Floating and the
# Docked layout, each on the light and the dark theme, with its pictures
# <layout>-<theme>-relief.png and <layout>-<theme>-exclude.png in <dir>.
#
# What to look for: the ridges stand on the box's top and sides in the
# appearance's color and read as relief from every side; the hole and the
# bottom are in the legend's gray; the card's rows are whole, the Exclude
# boxes with their counts; the legend is readable on both backgrounds.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-print-appearance-look.sh <dir>
set -uo pipefail
dir=${1:?usage: tools/ui-print-appearance-look.sh <dir>}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
UI_PICTURES=$dir UI_VARIANTS="floating-light floating-dark docked-light docked-dark" \
  exec bash "$here/ui-print-appearance-test.sh"
