# SPDX-License-Identifier: MIT
# The sketch Rectangular Pattern's Guide Curve and Size Increment
# (mitcad#3525): the steps tools/ui-scripts/sketch-pattern-guide.mitcad-ui
# shares with the Linux test and app.ui-windows-sketch-pattern-guide, in the
# Qt frontend, Floating and Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-pattern-guide
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-pattern-guide-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-pattern-guide")
  set_tests_properties(app.ui-macos-sketch-pattern-guide PROPERTIES
    TIMEOUT 660 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
