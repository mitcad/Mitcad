# SPDX-License-Identifier: MIT
# The message band's stub dismissed with its own × and the message
# history's scroll bar whole within its panel (mitcad#5787): the shared
# steps of tools/ui-message-band-dismiss-test.sh in the Qt frontend,
# Floating, with macOS's own scroll bars, in the default and a shorter
# window, opened from the stub and from View › Message History.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-message-band-dismiss
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-message-band-dismiss-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-message-band-dismiss")
  set_tests_properties(app.ui-macos-message-band-dismiss PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
