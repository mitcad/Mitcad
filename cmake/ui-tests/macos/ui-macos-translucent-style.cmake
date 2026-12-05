# SPDX-License-Identifier: MIT
# View › Visual Style › Translucent (mitcad#3256): the shared steps of
# tools/ui-translucent-style-test.sh in the Qt frontend, in the Floating and
# the Docked layout, the style chosen in the AppKit menu bar.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-translucent-style
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-translucent-style-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-translucent-style")
  set_tests_properties(app.ui-macos-translucent-style PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
