# SPDX-License-Identifier: MIT
# One Open and one Save As with their places (mitcad#2628): the shared
# steps of tools/ui-open-save-places-test.sh: Open... from This computer
# through the file dialog, Save As... into a project, Open... from
# Projects and with Read-only.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-open-save-places
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-open-save-places-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-open-save-places")
  set_tests_properties(app.ui-macos-open-save-places PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
