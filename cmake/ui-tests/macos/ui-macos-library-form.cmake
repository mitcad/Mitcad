# SPDX-License-Identifier: MIT
# The form of a configurable library design in Insert from Library and Edit
# Options (mitcad#2691): the shared steps of tools/ui-library-form-test.sh in
# the Qt frontend, with a synthetic cable box library fetched from a local
# git repository: Length typed and inserted, the same values reusing the
# component, and one occurrence changed alone.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-library-form
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-library-form-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-library-form")
  set_tests_properties(app.ui-macos-library-form PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
