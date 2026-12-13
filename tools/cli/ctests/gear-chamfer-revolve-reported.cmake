# SPDX-License-Identifier: MIT
# A gear chamfered by a full Revolve Cut whose slanted side a reference
# line splits into two edges, on the reported design of GitHub
# mitcad/Mitcad#1578 (mitcad#4527), found by its content id in
# github-1578/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (gear-chamfer-revolve-reported-test.py): as opened, after Revolve1 and
# Sketch4 are edited with their saved definitions and recomputed, and
# reopened, the gear is valid (Check Geometry), has the volume of the same
# Cut with the side one edge and its centre of mass on its axis, and the
# other bodies (the excluded motor's) are as before Revolve1. Port patch
# 4527 (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.gear_chamfer_revolve_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/gear-chamfer-revolve-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/gear-chamfer-revolve-reported")
  set_tests_properties(cli.gear_chamfer_revolve_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "gear chamfer revolve reported: skipped")
endif()
