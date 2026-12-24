# SPDX-License-Identifier: MIT
# Tab and Shift+Tab in the 3D View's value editor follow the panel's own
# order (mitcad#5623, mitcad#5662): Points from Coordinates filled from the
# keyboard, the steps tools/ui-scripts/value-editor-tab.mitcad-ui shares
# with the Linux test and app.ui-windows-value-editor-tab, in the Qt
# frontend, in the Floating and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-value-editor-tab
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-value-editor-tab-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-value-editor-tab")
  set_tests_properties(app.ui-macos-value-editor-tab PROPERTIES
    TIMEOUT 660 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
