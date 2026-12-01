# SPDX-License-Identifier: MIT
# The command walk (mitcad#2793): every command opened and closed again, in
# English, as a command smoke test; the languages have their start tests
# (ui-macos-language.cmake).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-command-walk
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-command-walk-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-command-walk")
  set_tests_properties(app.ui-macos-command-walk PROPERTIES
    TIMEOUT 2100 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
