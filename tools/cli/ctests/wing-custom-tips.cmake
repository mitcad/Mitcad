# SPDX-License-Identifier: MIT
# Guided wingtips, winglets and transitions between panels (mitcad#7785;
# wing-custom-tips-geometry-test.py) with the real kernel: valid closed bodies
# of the volumes that docs/wings.md's definitions give by hand, a winglet's
# lengths and frames on both halves, one tangent plane or one curvature where
# they are asked for, and guide curves that cross refused in words.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.wing_custom_tips
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-custom-tips-geometry-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-custom-tips")
  set_tests_properties(geometry.wing_custom_tips PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
