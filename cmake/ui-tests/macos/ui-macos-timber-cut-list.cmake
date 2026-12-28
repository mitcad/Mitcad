# SPDX-License-Identifier: MIT
# The Cut List of timber (mitcad#7302): the shared steps of
# tools/ui-timber-cut-list-test.sh
# (tools/ui-scripts/timber-cut-list.mitcad-ui) in the Qt frontend, run by
# tools/ui-macos-wood-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-timber-cut-list
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" timber-cut-list
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-timber-cut-list")
  set_tests_properties(app.ui-macos-timber-cut-list PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
