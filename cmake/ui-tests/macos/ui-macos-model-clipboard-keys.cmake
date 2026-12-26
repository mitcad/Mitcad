# SPDX-License-Identifier: MIT
# The Copy and Paste keys of components and bodies (mitcad#6585): the steps
# tools/ui-scripts/model-clipboard-keys.mitcad-ui shares with the Linux test
# and app.ui-windows-model-clipboard-keys, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-model-clipboard-keys
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-model-clipboard-keys-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-model-clipboard-keys")
  set_tests_properties(app.ui-macos-model-clipboard-keys PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
