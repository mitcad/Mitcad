# SPDX-License-Identifier: MIT
# The Simulate workspace's print strength studies (mitcad#5986): the steps
# tools/ui-scripts/simulate-print-strength.mitcad-ui shares with the Linux
# test and app.ui-windows-simulate-print-strength, in the Qt frontend's
# Floating layout and Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-print-strength
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-print-strength-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-print-strength")
  set_tests_properties(app.ui-macos-simulate-print-strength PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
