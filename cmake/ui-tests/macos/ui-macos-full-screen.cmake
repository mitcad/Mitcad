# SPDX-License-Identifier: MIT
# View › Full Screen (mitcad#3150, a follow-up of mitcad#3100) in the shared
# Qt UI, in the Floating and the Docked layout: the View menu and the
# system's own full screen from a normal and a zoomed window, back as they
# were, the check mark following the system's state (Linux:
# tools/ui-full-screen-test.sh, Windows: app.ui-windows-full-screen).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-full-screen
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-full-screen-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-full-screen")
  set_tests_properties(app.ui-macos-full-screen PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
