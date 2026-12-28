# SPDX-License-Identifier: MIT
# The target Lightest in the Simulate workspace (mitcad#6645): the steps
# tools/ui-scripts/simulate-lightest.mitcad-ui shares with the Linux test
# and app.ui-windows-simulate-lightest, in the Qt frontend's Floating layout
# and Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-lightest
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-lightest-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-lightest")
  set_tests_properties(app.ui-macos-simulate-lightest PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
