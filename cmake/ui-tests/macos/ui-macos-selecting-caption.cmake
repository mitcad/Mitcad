# SPDX-License-Identifier: MIT
# The selection button that takes the picks says Selecting… (mitcad#3541):
# the shared steps of tools/ui-selecting-caption-test.sh in the Qt
# frontend, Floating and Docked, light and dark, at 100 % and 175 %.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-selecting-caption
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-selecting-caption-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-selecting-caption")
  set_tests_properties(app.ui-macos-selecting-caption PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
