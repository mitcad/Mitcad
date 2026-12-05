# SPDX-License-Identifier: MIT
# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255), the walk-through of mitcad#3435: the shared steps of
# tools/ui-parameter-grouping-test.sh in the Qt frontend, both groupings
# and scopes, the sort, Find in Browser and Find in Timeline from the
# headings, a sketch's references changed with the window open, a
# parameter added in a grouped view, the user's groups kept, and two
# designs reopened after a restart with their own grouping.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-parameter-grouping
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-parameter-grouping-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-parameter-grouping")
  set_tests_properties(app.ui-macos-parameter-grouping PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
