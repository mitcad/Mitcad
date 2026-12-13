# SPDX-License-Identifier: MIT
# Warnings at the pointer (mitcad#4510): the shared steps of
# tools/ui-pointer-warnings-test.sh in the Qt frontend, both layouts: Rename
# refused while a sketch is open beside the pointer with Warnings at cursor
# on, in the band only with it off; Show Warning History at the click.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-pointer-warnings
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-pointer-warnings-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-pointer-warnings")
  set_tests_properties(app.ui-macos-pointer-warnings PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
