# SPDX-License-Identifier: MIT
# A Wing Structure's sheeting, D-box and hollow shell (mitcad#7785;
# wing-skins-test.py) with the real kernel: thickness square to the surface,
# the unchanged outside, contact with the ribs, a D-box that follows its spar,
# and skins that are refused.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.wing_skins
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-skins-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/wing-skins")
  set_tests_properties(geometry.wing_skins PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
