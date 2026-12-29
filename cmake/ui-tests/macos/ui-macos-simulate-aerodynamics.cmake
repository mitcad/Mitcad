# SPDX-License-Identifier: MIT
# Aerodynamics studies and Test Flight (mitcad#6073, mitcad#6077): the steps
# tools/ui-scripts/simulate-aerodynamics.mitcad-ui shares with the Linux
# test and app.ui-windows-simulate-aerodynamics, in the Qt frontend's
# Floating layout and Docked toolbar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-simulate-aerodynamics
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-simulate-aerodynamics-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-simulate-aerodynamics")
  # Leave room for both 48 s layouts and the GUI watchdog margin.
  set_tests_properties(app.ui-macos-simulate-aerodynamics PROPERTIES
    TIMEOUT 160 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
