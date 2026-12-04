# SPDX-License-Identifier: MIT
# The Gear panel's controls whole and reachable (mitcad#2990, GitHub
# mitcad/Mitcad#993): the shared steps of tools/ui-gear-panel-fit-test.sh in
# the Qt frontend, Floating and Docked in English and Floating in Spanish,
# no input of the panel logged clipped, a low window's form scrolled and OK
# clicked under it.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-gear-panel-fit
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-gear-panel-fit-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-gear-panel-fit")
  set_tests_properties(app.ui-macos-gear-panel-fit PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
