#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-drawings-test.sh app/drawings app/browser app/files app/MainWindow.cpp
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing core/model-drawing/src core/model-api/src/drawings.rs core/model-api/src/drawing.rs
# check-all sources: core/model/src/document/drawings.rs tools/cli core/model-api/src/drawing_annotations.rs
# check-all sources: core/model-api/src/annotations.rs core/model/src/document/library_parts.rs
# check-all sources: core/model-api/src/drawing_tables.rs core/model-api/src/drawing_templates.rs
# check-all sources: core/model-api/src/cut_sheets.rs app/framework/Ribbon.cpp app/framework/FloatingLayout.cpp
# The second part of tools/ui-drawings-test.sh (mitcad#5989: every test in
# the bundle checks at most 100 s), twice a day (tools/test-categories.tsv):
# on an assembly in the Floating layout a front view, a parts list and a
# balloon, the view dragged with its list, Export… SVG, a placement deleted
# and undone, the parts list's hint; File › Export Drawing written again as
# it is; a cut sheet's DXF; Model Items on a sheet of three views. The
# script's header names each step.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawings-more-test.sh
export UI_DRAWINGS_PART=more
# shellcheck source=tools/ui-drawings-test.sh
source "$(dirname "$0")/ui-drawings-test.sh"
