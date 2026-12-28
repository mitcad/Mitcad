# SPDX-License-Identifier: MIT
# The Settings window over a design in the system's full screen
# (mitcad#7289) in the shared Qt UI, in the Floating and the Docked layout:
# opened from the system's menu, Cmd+comma, a settings button and the
# command search it is attached above the design in the active Space, and no
# other Space is made or switched to (the decisions alone, on every
# platform: app.unit's settingsFullScreenTests).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-settings-full-screen
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-settings-full-screen-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-settings-full-screen")
  set_tests_properties(app.ui-macos-settings-full-screen PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
