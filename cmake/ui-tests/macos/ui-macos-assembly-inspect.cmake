# SPDX-License-Identifier: MIT
# The Assembly tab's Inspect group (mitcad#7585): the shared steps of
# tools/ui-assembly-inspect-test.sh in the Qt frontend, in both layouts.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-assembly-inspect
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-assembly-inspect-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-assembly-inspect")
  set_tests_properties(app.ui-macos-assembly-inspect PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
