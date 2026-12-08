# SPDX-License-Identifier: MIT
# A geometric constraint's accepted picks in Preferences › Display ›
# Selection color on macOS (mitcad#3648): the shared steps of
# tools/ui-sketch-constraint-pick-color-test.sh in the Settings window, the
# pending pick in the Hover color, Sketch Dimension's pick in its own green.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-constraint-pick-color
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-constraint-pick-color-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-constraint-pick-color")
  set_tests_properties(app.ui-macos-sketch-constraint-pick-color PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
