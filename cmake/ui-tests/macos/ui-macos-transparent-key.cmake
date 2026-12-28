# SPDX-License-Identifier: MIT
# Transparent by a key (mitcad#7412, Cmd+T): the shared steps of
# tools/ui-transparent-key-test.sh in the Qt frontend, in the Floating
# layout, then after a restart in the Docked one.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-transparent-key
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-transparent-key-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-transparent-key")
  set_tests_properties(app.ui-macos-transparent-key PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
