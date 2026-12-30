# SPDX-License-Identifier: MIT
# The upper corners of a plate with a round top in its side view, on the
# reporter's drawing (mitcad#7745, GitHub mitcad/Mitcad#2067), found by its
# content id in github-2067/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (drawing-round-corner-reported-test.py): each is a corner a click of
# the Dimension tool and a drawing tool's snap take, and a dimension to a
# lower one measures the full height (skipped without the design; the mock
# kernel's case, where the radius changes, is in core/model-tests/
# drawing-views' round_corner_7745_tests).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_round_corner_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-round-corner-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-round-corner-reported")
  set_tests_properties(cli.drawing_round_corner_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "drawing round corner reported: skipped")
endif()
