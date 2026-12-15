# SPDX-License-Identifier: MIT
# Settings kept across Save, Quit MitCad and relaunch (mitcad#3940, GitHub
# mitcad/Mitcad#1171): Orbit speed, Orbit center and Theme over six starts,
# new designs saved through the system's save panel and, in a second round,
# through Qt's own dialog. It runs MitCad on its NORMAL settings store (the
# login's ~/Library/Preferences), which it exports first and puts back on
# exit: for the dedicated macOS test login only, so it is ctest's SKIP
# unless MITCAD_UI_NORMAL_SETTINGS=1 is set in the environment
# (tools/ui-macos-settings-persistence-test.sh).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-settings-persistence
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-settings-persistence-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-settings-persistence")
  set_tests_properties(app.ui-macos-settings-persistence PROPERTIES
    TIMEOUT 1800 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
