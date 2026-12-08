# SPDX-License-Identifier: MIT
# A typed Angle of a Line chain's first line stays its angle dimension from
# the sketch's x axis (mitcad#3598): the shared steps of
# tools/ui-sketch-line-axis-angle-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-line-axis-angle
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-line-axis-angle-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-line-axis-angle")
  set_tests_properties(app.ui-macos-sketch-line-axis-angle PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
