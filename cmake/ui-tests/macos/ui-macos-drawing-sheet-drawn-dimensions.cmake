# SPDX-License-Identifier: MIT
# Snaps and picks on geometry drawn on the sheet (mitcad#5553): the shared
# steps of tools/ui-drawing-sheet-drawn-dimensions-test.sh in the Qt
# frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drawing-sheet-drawn-dimensions
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drawing-sheet-drawn-dimensions-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drawing-sheet-drawn-dimensions")
  set_tests_properties(app.ui-macos-drawing-sheet-drawn-dimensions PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
