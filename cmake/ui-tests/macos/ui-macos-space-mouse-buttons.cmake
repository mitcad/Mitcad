# SPDX-License-Identifier: MIT
# Settings › Navigation's 3D Mouse tab adds a physical 3D mouse button's
# row (mitcad#2678): the steps tools/ui-scripts/space-mouse-buttons.mitcad-ui
# shares with the Linux test and app.ui-windows-space-mouse-buttons, in the
# Qt frontend (IOKit HID finds no device in the VM; the test driver gives
# the presses).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-space-mouse-buttons
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-space-mouse-buttons-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-space-mouse-buttons")
  set_tests_properties(app.ui-macos-space-mouse-buttons PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
