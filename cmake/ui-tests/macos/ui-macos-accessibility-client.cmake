# SPDX-License-Identifier: MIT
# Another program reading the window through macOS' accessibility interface
# during Finish Sketch, Extrude and the view turns (mitcad#7362, GitHub
# mitcad/Mitcad#2029), Floating and Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND TARGET mitcad-ax-walk
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-accessibility-client
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-accessibility-client-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "$<TARGET_FILE:mitcad-ax-walk>"
            "${CMAKE_BINARY_DIR}/ui-macos-accessibility-client")
  set_tests_properties(app.ui-macos-accessibility-client PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
