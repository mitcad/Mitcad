# SPDX-License-Identifier: MIT
# Symbols on a drawing's sheet (mitcad#7453): Add Symbol's points on the
# sheet's grid and on a view's edges, ended by Esc, a right click and Enter
# on the sheet; a placed symbol hovered, selected, dragged onto the grid,
# turned in Properties and deleted. In the Floating layout.
# The Linux test is tools/ui-symbols-sheet-7453-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-symbols-sheet-7453
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-symbols-sheet-7453-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-symbols-sheet-7453")
  set_tests_properties(app.ui-macos-symbols-sheet-7453 PROPERTIES
    TIMEOUT 130 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
