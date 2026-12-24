# SPDX-License-Identifier: MIT
# Optimize Infill in the Simulate workspace (mitcad#6068): the steps
# tools/ui-scripts/simulate-optimize-infill.mitcad-ui shares with the Linux
# test and app.ui-windows-simulate-optimize-infill, in the Qt frontend's
# Floating layout and Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-optimize-infill
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-optimize-infill-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-optimize-infill")
  set_tests_properties(app.ui-macos-simulate-optimize-infill PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
