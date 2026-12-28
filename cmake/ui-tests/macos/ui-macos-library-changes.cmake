# SPDX-License-Identifier: MIT
# What a design's copy of a library process changes from it (mitcad#7111):
# marked, counted, listed, reset and undone in the Processes manager; the
# Linux test's shared input script in Qt, light and dark.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-library-changes
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-library-changes-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-library-changes")
  set_tests_properties(app.ui-macos-library-changes PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
