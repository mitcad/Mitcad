# SPDX-License-Identifier: MIT
# Size per Step across the pattern only (mitcad#5710,
# in-plane-size-step-reported-test.py) on the reported 100 x 60 x 3 mm
# plate, made by mitcad-cli: a Rectangular Pattern of a 4 mm cut, 10 x 6,
# Size per Step 90 along X, opens both faces of the plate at every copy
# with a fixed distance, two sides, Through All and To Object, its volume
# 18000 - 3 times the openings' area; without the option the copies are
# shallower, as before.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.in_plane_size_step_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/in-plane-size-step-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/in-plane-size-step-reported")
  set_tests_properties(cli.in_plane_size_step_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
