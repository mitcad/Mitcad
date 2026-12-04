# SPDX-License-Identifier: MIT
# Undo, Redo and Delete in Edit Parameters on macOS (mitcad#3386): the
# shared steps of tools/ui-parameters-undo-delete-test.sh with the Mac's
# keys.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-parameters-undo-delete
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-parameters-undo-delete-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-parameters-undo-delete")
  set_tests_properties(app.ui-macos-parameters-undo-delete PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
