# SPDX-License-Identifier: MIT
# A design closed while its menu is open (mitcad#3341): the shared steps of
# tools/ui-context-menu-close-test.sh in the Qt frontend's Floating layout,
# File › Close, the tab's ×, a window's close button and Quit each with the
# closing design's 3D View or sketch tool menu open, without the abort of
# MitCad 0.78.0, the other design usable and the session ending cleanly.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-context-menu-close
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-context-menu-close-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-context-menu-close")
  set_tests_properties(app.ui-macos-context-menu-close PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
