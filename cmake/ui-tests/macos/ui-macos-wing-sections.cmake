# SPDX-License-Identifier: MIT
# A wing of several sections (mitcad#7196): the reference wing built in the
# Floating layout, a stored one edited in the Docked layout; the shared steps
# of tools/ui-wing-sections-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wing-sections
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wing-sections-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-wing-sections")
  # Allow two 60 s layout runs, startup and the GUI watchdog margin.
  set_tests_properties(app.ui-macos-wing-sections PROPERTIES
    TIMEOUT 180 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
