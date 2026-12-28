# SPDX-License-Identifier: MIT
# A feature named in its command's panel and a sketch in the Sketch Palette
# (mitcad#6699, GitHub mitcad/Mitcad#1925): the steps
# tools/ui-scripts/feature-name-in-panel.mitcad-ui shares with the Linux
# test and app.ui-windows-feature-name-in-panel, in the Qt frontend, in the
# Floating and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-feature-name-in-panel
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-feature-name-in-panel-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-feature-name-in-panel")
  set_tests_properties(app.ui-macos-feature-name-in-panel PROPERTIES
    TIMEOUT 400 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
