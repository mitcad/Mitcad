# SPDX-License-Identifier: MIT
# Trim and Break at lone points on a circle on the reported design of MitCad
# Cloud report #1325 (mitcad#3748, after mitcad#3681), in cloud-1325/ under
# MITCAD_MITCAD_REPORTED (sketch-trim-points-reported-test.py): Trim at the
# report's clicks over the top half of Sketch2's circle removes exactly the
# half between the two points, and Break there splits the circle into the
# two arcs between them (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_trim_points_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-trim-points-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-trim-points-reported")
  set_tests_properties(cli.sketch_trim_points_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sketch trim points reported: skipped")
endif()
