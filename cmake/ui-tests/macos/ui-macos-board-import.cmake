# SPDX-License-Identifier: MIT
# Circuit boards from .kicad_pcb files (mitcad#2648): the shared steps of
# tools/ui-board-import-test.sh in the Qt frontend, File > Import of the
# reader's sample board into a new design, Insert Board's defaults.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-board-import
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-board-import-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-board-import")
  set_tests_properties(app.ui-macos-board-import PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
