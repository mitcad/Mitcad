# SPDX-License-Identifier: MIT
# Pattern on Path's run on the reported design of GitHub mitcad/Mitcad#1156
# (mitcad#3477, after mitcad#3419), found by its content id in github-1156/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (pattern-on-path-run-reported-test.py): the slot patterned along the four
# edges of the rounded outline with the report's settings previews a run
# that starts at the first edge's end, 75 mm from the slot, and ends 116 mm
# on, short of the first bend 150 mm on, so the copies stand in a straight
# row; with Start Point at the slot, and with Flip, the run crosses the bend
# 75 mm on and the copies and their dots follow the half circle, turned with
# the path; preview and OK agree (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pattern_on_path_run_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pattern-on-path-run-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pattern-on-path-run-reported")
  set_tests_properties(cli.pattern_on_path_run_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "pattern on path run reported: skipped")
endif()
