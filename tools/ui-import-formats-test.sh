#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files tools/cli tools/ui-import-test.sh
# check-all sources: core/import core/f3d core/freecad core/ipt core/zip core/tests
# check-all sources: core/ffi-imports/src/f3d_import.rs core/ffi-imports/src/fcstd_import.rs core/ffi-imports/src/ipt_import.rs
# check-all sources: core/ffi-imports/src/ipt_history.rs core/ffi-imports/src/iam_import.rs core/ffi-imports/src/ifc_import.rs
# check-all sources: core/ffi-imports/src/solidcraft_import.rs core/ffi-imports/src/dwg_import.rs core/ifc core/solidcraft core/dwg
# check-all sources: core/dump core/asm core/f3d-names core/f3d-file core/f3d-design core/f3d-decode
# check-all sources: core/import-base core/import-ifc core/import-fcstd core/import-solidcraft core/import-replay
# check-all sources: core/import-joints core/import-sheet core/import-primitives core/import-appearances
# The formats' part of the files' UI test (mitcad#6062):
# tools/ui-import-test.sh run with UI_IMPORT_PART=formats, which opens a
# file of each imported format through File > Open and reads its import
# report (FreeCAD documents, a real .ipt part, an .iam assembly with a
# missing part, SolidCraft designs and another program's .sc file, IFC
# models, a DWG drawing, an .f3d part, also stopped and cancelled), so that
# ui-import itself stays under a bundle check's 100 s. Run twice a day
# (tools/test-categories.tsv). Change the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-import-formats-test.sh

UI_IMPORT_PART=formats
# shellcheck source=tools/ui-import-test.sh
source "$(dirname "$0")/ui-import-test.sh"
