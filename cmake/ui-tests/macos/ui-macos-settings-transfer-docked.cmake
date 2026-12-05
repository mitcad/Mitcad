# SPDX-License-Identifier: MIT
# Export and Import Settings with the Docked layout's panels (mitcad#3436,
# follow-up of mitcad#3258) through the shared input scripts on macOS
# (Linux: tools/ui-settings-transfer-docked-test.sh, Windows:
# app.ui-windows-settings-transfer-docked).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-settings-transfer-docked
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-settings-transfer-docked-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-settings-transfer-docked")
  set_tests_properties(app.ui-macos-settings-transfer-docked PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
