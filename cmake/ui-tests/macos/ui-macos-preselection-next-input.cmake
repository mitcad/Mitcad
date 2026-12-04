# SPDX-License-Identifier: MIT
# A selection made before a command and the input that takes the next
# click (mitcad#3168): the Linux test's shared input script
# (tools/ui-preselection-next-input-test.sh).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli)
  add_test(NAME app.ui-macos-preselection-next-input
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-preselection-next-input-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-preselection-next-input")
  set_tests_properties(app.ui-macos-preselection-next-input PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
