# SPDX-License-Identifier: MIT
# Wing (mitcad#6185): previewed and canceled, made from user parameters,
# edited and followed by its root chord, in the Floating and the Docked
# layout; the shared steps of tools/ui-wing-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wing
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wing-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-wing")
  set_tests_properties(app.ui-macos-wing PROPERTIES
    TIMEOUT 100 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
