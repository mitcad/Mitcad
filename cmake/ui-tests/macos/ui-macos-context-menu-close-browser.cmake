# SPDX-License-Identifier: MIT
# A design closed while a menu of its Browser or its timeline is open
# (mitcad#6568): the shared steps of
# tools/ui-context-menu-close-browser-test.sh in the Qt frontend's Floating
# layout, without the abort of MitCad 0.87.0, the other design usable and
# the session ending cleanly.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-context-menu-close-browser
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-context-menu-close-browser-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-context-menu-close-browser")
  set_tests_properties(app.ui-macos-context-menu-close-browser PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
