# SPDX-License-Identifier: MIT
# Editing comments and replies after they were written (mitcad#3549,
# mitcad#3738): the shared steps of tools/ui-comments-edit-test.sh in the
# Qt frontend, Docked and then Floating, kept in the saved file.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-comments-edit
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-comments-edit-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-comments-edit")
  set_tests_properties(app.ui-macos-comments-edit PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
