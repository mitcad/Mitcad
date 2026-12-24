# SPDX-License-Identifier: MIT
# The Simulate bar and card per study type (mitcad#5947): the steps
# tools/ui-scripts/simulate-bar.mitcad-ui shares with the Linux test and
# app.ui-windows-simulate-bar, in the Qt frontend's Floating layout and
# Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-bar
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-bar-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-bar")
  set_tests_properties(app.ui-macos-simulate-bar PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
