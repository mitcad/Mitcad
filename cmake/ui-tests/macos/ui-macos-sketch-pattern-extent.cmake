# SPDX-License-Identifier: MIT
# The sketch Rectangular Pattern's Distance Type (mitcad#3957): the steps
# tools/ui-scripts/sketch-pattern-extent.mitcad-ui shares with the Linux test
# and app.ui-windows-sketch-pattern-extent, in the Qt frontend, Floating and
# Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-pattern-extent
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-pattern-extent-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-pattern-extent")
  set_tests_properties(app.ui-macos-sketch-pattern-extent PROPERTIES
    TIMEOUT 660 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
