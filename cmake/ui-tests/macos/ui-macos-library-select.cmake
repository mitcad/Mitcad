# SPDX-License-Identifier: MIT
# The component selected in Insert from Library, read by itself after the
# tiles (mitcad#7269): the shared steps of tools/ui-library-select-test.sh in
# the Qt frontend, with a synthetic library of 48 components fetched from a
# local git repository, and the check of the log's order.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-library-select
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-library-select-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-library-select")
  set_tests_properties(app.ui-macos-library-select PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
