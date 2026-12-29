# SPDX-License-Identifier: MIT
# A wing's ribs and spars (mitcad#7196): a structure built in the Floating
# layout, a stored one edited in the Docked layout; the shared steps of
# tools/ui-wing-structure-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wing-structure
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wing-structure-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-wing-structure")
  # Allow two 60 s layout runs, startup and the GUI watchdog margin.
  set_tests_properties(app.ui-macos-wing-structure PROPERTIES
    TIMEOUT 180 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
