# SPDX-License-Identifier: MIT
# Saved Positions of an assembly (mitcad#3705, follow-up of mitcad#3395):
# the Browser's Positions folder (rename, delete and Undo, a double-click
# shows one, Capture Position from its menu), Projection Position from a
# projected line's context menu, Project's Position chooser and Show
# Position's panel, Floating and Docked. The shared steps of
# tools/ui-assembly-positions-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-assembly-positions
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-assembly-positions-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-assembly-positions")
  set_tests_properties(app.ui-macos-assembly-positions PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
