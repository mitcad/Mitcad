# SPDX-License-Identifier: MIT
# Restart for the preferences read only at a start (mitcad#3008) in the
# shared Qt Settings window: Restart Now shows while such a change waits,
# not per slider step nor for a setting applied at once, and restarts with
# the design (tools/ui-scripts/macos-startup-restart.mitcad-ui).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-startup-restart
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-startup-restart-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-startup-restart")
  set_tests_properties(app.ui-macos-startup-restart PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
