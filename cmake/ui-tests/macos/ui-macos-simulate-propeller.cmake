# SPDX-License-Identifier: MIT
# The Simulate workspace's propeller studies (mitcad#6074, mitcad#6123): the steps
# tools/ui-scripts/simulate-propeller.mitcad-ui shares with the Linux test and
# app.ui-windows-simulate-propeller, in the Qt frontend's Floating layout and
# Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-propeller
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-propeller-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-propeller")
  set_tests_properties(app.ui-macos-simulate-propeller PROPERTIES
    TIMEOUT 460 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
