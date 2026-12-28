# SPDX-License-Identifier: MIT
# Named sets of keyboard shortcuts (mitcad#7316): the shared steps of
# tools/ui-shortcut-sets-test.sh in the Qt frontend: sets made and switched
# with the keyboard in the Floating layout, then after a restart in the
# Docked one, with the text at 150 %.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-shortcut-sets
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-shortcut-sets-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-shortcut-sets")
  set_tests_properties(app.ui-macos-shortcut-sets PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
