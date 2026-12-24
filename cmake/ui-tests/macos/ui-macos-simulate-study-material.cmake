# SPDX-License-Identifier: MIT
# Study Material's body's own material and a study's override (mitcad#5925):
# the steps tools/ui-scripts/simulate-study-material.mitcad-ui shares with
# the Linux test and app.ui-windows-simulate-study-material, in the Qt
# frontend's Floating layout and Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-study-material
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-study-material-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-study-material")
  set_tests_properties(app.ui-macos-simulate-study-material PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
