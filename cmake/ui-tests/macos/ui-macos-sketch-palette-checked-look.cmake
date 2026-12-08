# SPDX-License-Identifier: MIT
# The Sketch Palette's checked buttons (mitcad#3709): the shared steps of
# tools/ui-sketch-palette-checked-look-test.sh in the Qt frontend, a
# family's variant, single buttons and a constraint drawn with their icons
# inside the accent outline, never filled, Docked and Floating, light and
# dark.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-palette-checked-look
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-palette-checked-look-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sketch-palette-checked-look")
  set_tests_properties(app.ui-macos-sketch-palette-checked-look PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
