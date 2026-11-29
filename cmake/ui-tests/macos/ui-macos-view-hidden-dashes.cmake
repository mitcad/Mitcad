# SPDX-License-Identifier: MIT
# Anchored hidden-edge dashes on the core profile (mitcad#2732): the shared
# steps of tools/ui-view-hidden-dashes-test.sh and
# tools/ui-windows-view-hidden-dashes-test.ps1 in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-view-hidden-dashes
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-view-hidden-dashes-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-view-hidden-dashes")
  set_tests_properties(app.ui-macos-view-hidden-dashes PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
