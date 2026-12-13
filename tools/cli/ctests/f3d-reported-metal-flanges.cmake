# SPDX-License-Identifier: MIT
# A reported metal case (mitcad#4267, mitcad#4300, mitcad#4318, GitHub
# #1473; f3d-reported-metal-flanges-test.py): its four sheet-metal faces and
# their edge flanges come in parametric, no item falls back, the second
# cut's sketch lies on its face, the flat patterns stay out of the bodies
# and the replay is kept with no stored body (skipped without the archive).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_metal_flanges
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-metal-flanges-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-metal-flanges")
  set_tests_properties(cli.f3d_reported_metal_flanges PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported metal flanges: skipped")
endif()
