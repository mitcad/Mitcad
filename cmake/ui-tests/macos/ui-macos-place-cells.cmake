# SPDX-License-Identifier: MIT
# Several cells at once in Place Component (mitcad#3997): the shared steps
# of tools/ui-place-cells-test.sh in the Qt frontend (the preview follows
# the pointer over the grid, clicks toggle cells, the pointer's cell, a drag
# chooses the free cells of a block, Fill Free Cells, one undo step per
# Place), with a synthetic library fetched from a local git repository.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-place-cells
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-place-cells-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-place-cells")
  set_tests_properties(app.ui-macos-place-cells PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
