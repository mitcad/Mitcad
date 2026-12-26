# SPDX-License-Identifier: MIT
# A file and a link the system sends while a design opens wait for it
# (mitcad#6763): the steps tools/ui-scripts/file-open-busy.mitcad-ui shares
# with the Linux test, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-file-open-busy
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-file-open-busy-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-file-open-busy")
  set_tests_properties(app.ui-macos-file-open-busy PROPERTIES
    TIMEOUT 180 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
