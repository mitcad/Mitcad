# SPDX-License-Identifier: MIT
# The command panel's icons at a size of their own (mitcad#7665): the shared
# steps of tools/ui-command-panel-icon-size-test.sh in the Qt frontend,
# Floating and Docked at 150 and 200 %.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-command-panel-icon-size
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-command-panel-icon-size-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-command-panel-icon-size")
  set_tests_properties(app.ui-macos-command-panel-icon-size PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
