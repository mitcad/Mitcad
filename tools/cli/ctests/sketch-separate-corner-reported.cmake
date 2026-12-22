# SPDX-License-Identifier: MIT
# The dimensioned corner of the reported design of GitHub mitcad/Mitcad#1814
# (mitcad#5778, after mitcad#5551) in github-1814/ under
# MITCAD_MITCAD_REPORTED (sketch-separate-corner-reported-test.py): the
# corner Sketch2's two lines share with no Coincident is listed as a joint;
# Delete of its symbol and Split at Point on either line give the vertical
# line an end of its own at the corner, constraints and dimensions as
# saved; each line's end then drags away alone and stays apart after
# opening again; undo undoes the drag, then the separation (skipped without
# the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_separate_corner_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-separate-corner-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-separate-corner-reported")
  set_tests_properties(cli.sketch_separate_corner_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sketch separate corner reported: skipped")
endif()
