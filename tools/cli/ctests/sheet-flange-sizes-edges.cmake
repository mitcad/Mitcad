# SPDX-License-Identifier: MIT
# A Flange on two edges lists its Angle and Length for the view, with the
# real kernel (mitcad#4727, after mitcad#3717; sheet-flange-sizes-edges-test.py):
# the preview of its edit lists `angle` and `length` on its first edge, as
# for the flange on that edge alone, no offsets or relief, and follows a
# changed Length and Angle; the same on two edges that do not meet, with the
# Length a parameter.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_flange_sizes_edges
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-sizes-edges-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-sizes-edges")
  set_tests_properties(cli.sheet_flange_sizes_edges PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
