#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate/MainWindowSimulateMesh.cpp app/simulate/MeshingText.cpp
# check-all sources: core/tetmesh/src core/model/src/simulation/meshing.rs core/model/src/document/simulation.rs
# check-all sources: core/model/src/document/simulation_mesh.rs core/model-api/src/simulation_mesh.rs
# check-all sources: tools/ui-scripts/simulate-meshing-reported-whole.mitcad-ui
# check-all sources: tools/ui-simulate-meshing-reported-test.sh tools/meshing-lines.awk
# Generate Mesh on the design of GitHub #1941 to its end (mitcad#6941):
# tools/ui-simulate-meshing-reported-test.sh run with
# MESHING_REPORTED_PART=whole. It takes minutes, so it is run twice a day
# (tools/test-categories.tsv). Change the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-meshing-reported-whole-test.sh

MESHING_REPORTED_PART=whole
# shellcheck source=tools/ui-simulate-meshing-reported-test.sh
source "$(dirname "$0")/ui-simulate-meshing-reported-test.sh"
