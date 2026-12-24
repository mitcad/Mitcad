# SPDX-License-Identifier: MIT
# Elastic Support, Point Mass, a pressure's liquid and a load's area
# (mitcad#6151): the steps tools/ui-scripts/simulate-conditions.mitcad-ui
# shares with the Linux test and app.ui-windows-simulate-conditions, in the
# Qt frontend's Floating layout and Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-conditions
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-conditions-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-conditions")
  set_tests_properties(app.ui-macos-simulate-conditions PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
