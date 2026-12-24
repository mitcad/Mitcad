# SPDX-License-Identifier: MIT
# An owner's design end to end in the Simulate workspace (mitcad#3352, mitcad#3881):
# the steps tools/ui-scripts/simulate-owner-design.mitcad-ui shares with the
# Linux test and app.ui-windows-simulate-owner-design, in the Qt frontend, on
# one of the owner's designs of the private test files (MITCAD_DESIGN_CORPUS);
# skipped without it.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-owner-design
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-owner-design-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-owner-design")
  set_tests_properties(app.ui-macos-simulate-owner-design PROPERTIES
    TIMEOUT 1000 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
