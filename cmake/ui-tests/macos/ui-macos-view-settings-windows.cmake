# SPDX-License-Identifier: MIT
# The view settings with two designs open (mitcad#4454, mitcad#4472): the
# shared steps of tools/ui-view-settings-windows-test.sh in the Qt frontend,
# a navigation preset chosen in the Settings window of one design reaching
# the other, and kept (not the macOS default Trackpad) after a restart.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-view-settings-windows
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-view-settings-windows-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-view-settings-windows")
  set_tests_properties(app.ui-macos-view-settings-windows PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
