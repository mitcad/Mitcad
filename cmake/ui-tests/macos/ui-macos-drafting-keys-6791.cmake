# SPDX-License-Identifier: MIT
# Delete and Cmd+Z in 2D drafting (mitcad#6791): the shared steps of
# tools/ui-drafting-keys-6791-test.sh in the Qt frontend: a selected line
# erased and brought back on the Model tab, in Sketch Mode and on a sheet, the
# typed text's own keys.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-keys-6791
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-keys-6791-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-keys-6791")
  set_tests_properties(app.ui-macos-drafting-keys-6791 PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
