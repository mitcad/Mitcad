# SPDX-License-Identifier: MIT
# Sketch Chamfer and Sketch Fillet on the rectangle of the reporter's design
# of MitCad Cloud report #1545 (mitcad#4086), found by its content id in
# cloud-1545/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (sketch-chamfer-midpoints-reported-test.py): one corner and all four
# corners, each chamfered and filleted, solve with no conflict and move no
# point of the sketch; the sides' Midpoint constraints stay on construction
# lines between the kept corners (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_chamfer_midpoints_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-chamfer-midpoints-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-chamfer-midpoints-reported")
  set_tests_properties(cli.sketch_chamfer_midpoints_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sketch chamfer midpoints reported: skipped")
endif()
