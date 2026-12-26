# SPDX-License-Identifier: MIT
# Shaft Groove (mitcad#6397): the shared steps of
# tools/ui-shaft-groove-test.sh in the Qt frontend, in the Floating and the
# Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-shaft-groove
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-shaft-groove-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-shaft-groove")
  set_tests_properties(app.ui-macos-shaft-groove PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
