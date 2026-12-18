# SPDX-License-Identifier: MIT
# A reported winged knob (mitcad#3765; f3d-reported-3765-test.py): no item
# falls back or comes in partial (a tangent distance from a point inside a
# circle, a thin extrusion of a sketch curve up to a face with an offset,
# the rounding of the top's edges through the wings' pinched tips), the cap's
# profile following the wings' sketch, and each named parameter raised by
# 20 % rebuilding without a failed feature, the nut's width with the rounding
# of the wider knob's top edges (mitcad#4141; skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_3765
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-3765-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-3765")
  set_tests_properties(cli.f3d_reported_3765 PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported 3765: skipped")
endif()
