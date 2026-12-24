#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files tools/cli tools/ui-import-test.sh
# check-all sources: core/model/src/document/repeated_parts.rs geometry/src/repeated_parts.cpp
# The assembly part of the files' UI test (mitcad#6062):
# tools/ui-import-test.sh run with UI_IMPORT_PART=assembly, which exports a
# pin where the design shows it and where its component has it (mitcad#19),
# and imports a STEP assembly as components and as one base feature with
# its repeated parts found (mitcad#1274, mitcad#1277, mitcad#1629), so that
# ui-import itself stays under a bundle check's 100 s. Run twice a day
# (tools/test-categories.tsv). Change the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-import-assembly-test.sh

UI_IMPORT_PART=assembly
# shellcheck source=tools/ui-import-test.sh
source "$(dirname "$0")/ui-import-test.sh"
