# SPDX-License-Identifier: MIT
# The Make tab (mitcad#1049): its tabs, the moved commands from it, the
# body card (Qt); in AppKit the same commands from its toolbar's actions.
# The AppKit frontend's only: the Qt frontend's steps are the Linux test's.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE AND MITCAD_MACOS_NATIVE_UI)
  add_test(NAME app.ui-macos-native-make-tab
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-make-tab-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-native-make-tab" native)
  set_tests_properties(app.ui-macos-native-make-tab PROPERTIES TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
