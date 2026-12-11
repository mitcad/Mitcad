# SPDX-License-Identifier: MIT
# A reported design said to stop at its first rounding (mitcad#4090;
# f3d-reported-cover-rounding-test.py): the import goes on to its end, the
# rounding whose corners meet is built exactly and parametric (mitcad#4129),
# so is the rounding that takes a narrow strip away rolling on its far edge
# (mitcad#4196), the symmetric join with a negative formula distance is
# parametric, the cut of text in a font not installed falls back with a note
# naming the font, and the parameters' formulas come in as expressions with
# their values (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_cover_rounding
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-cover-rounding-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-cover-rounding")
  set_tests_properties(cli.f3d_reported_cover_rounding PROPERTIES TIMEOUT 1500
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported cover rounding: skipped")
endif()
