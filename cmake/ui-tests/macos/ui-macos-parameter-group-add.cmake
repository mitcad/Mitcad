# SPDX-License-Identifier: MIT
# A group's Add User Parameter in Edit Parameters (mitcad#4495): the shared
# steps of tools/ui-parameter-group-add-test.sh in the Qt frontend, an
# empty row at the top of the right-clicked group, the parameter made in
# that group, two groups of the same name told apart, an unfinished row
# kept, Undo and Redo.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-parameter-group-add
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-parameter-group-add-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-parameter-group-add")
  set_tests_properties(app.ui-macos-parameter-group-add PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
