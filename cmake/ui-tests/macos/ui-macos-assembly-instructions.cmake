# SPDX-License-Identifier: MIT
# Assembly instructions (mitcad#7285): the shared steps of
# tools/ui-assembly-instructions-test.sh in the Qt frontend, Create Drawing's
# kind, a step's Note, Create Instructions… of the Explode panel and a base
# view's Step, kept with the design.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-assembly-instructions
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-assembly-instructions-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-assembly-instructions")
  set_tests_properties(app.ui-macos-assembly-instructions PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
