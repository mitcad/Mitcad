# SPDX-License-Identifier: MIT
# A tutorial's guide steps on the toolbar's own places (mitcad#2370) and the
# callout kept clear of a bottom timeline (mitcad#3046): the shared steps of
# tools/ui-guide-toolbar-test.sh in the Qt frontend, Floating and Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-guide-toolbar
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-guide-toolbar-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-guide-toolbar")
  set_tests_properties(app.ui-macos-guide-toolbar PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
