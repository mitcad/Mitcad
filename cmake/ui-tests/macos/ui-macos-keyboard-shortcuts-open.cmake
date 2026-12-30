# SPDX-License-Identifier: MIT
# Keyboard Shortcuts open beside the work, the workspaces' keys and Fixed by
# its key from Design (mitcad#7828, GitHub mitcad/Mitcad#2076): the shared
# steps of tools/ui-keyboard-shortcuts-open-test.sh in the Qt frontend, each
# in the Floating and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-keyboard-shortcuts-open
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-keyboard-shortcuts-open-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-keyboard-shortcuts-open")
  set_tests_properties(app.ui-macos-keyboard-shortcuts-open PROPERTIES
    TIMEOUT 660 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
