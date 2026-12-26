# SPDX-License-Identifier: MIT
# Glyphs drawn while a support's or a load's panel is open, and what is drawn
# over the results in the Simulate workspace (mitcad#6728): the steps
# tools/ui-scripts/simulate-overlays.mitcad-ui shares with the Linux test and
# app.ui-windows-simulate-overlays, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-overlays
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-overlays-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-overlays")
  set_tests_properties(app.ui-macos-simulate-overlays PROPERTIES
    TIMEOUT 260 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
