# SPDX-License-Identifier: MIT
# Sort menus alphabetically (mitcad#3260): the shared steps of
# tools/ui-sort-menus-test.sh in the Qt frontend, the toolbar's group menus
# and the view's context menu from A to Z within their sections while the
# preference is on, kept over a restart in another language, and in their
# configured order again once it is off; the navigation bar's Visual Style
# and View › Visual Style (mitcad#3635) with them, and in a fourth run in
# the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sort-menus
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sort-menus-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sort-menus")
  set_tests_properties(app.ui-macos-sort-menus PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
