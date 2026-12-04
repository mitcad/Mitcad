# SPDX-License-Identifier: MIT
# The Browser's isolated component marker (mitcad#3243): the shared steps of
# tools/ui-browser-isolated-marker-test.sh in the Qt frontend, the marker on
# the occurrences isolated themselves, left of the eye in both its places.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-browser-isolated-marker
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-browser-isolated-marker-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-browser-isolated-marker")
  set_tests_properties(app.ui-macos-browser-isolated-marker PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
