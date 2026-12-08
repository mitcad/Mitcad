# SPDX-License-Identifier: MIT
# The Browser's isolated body marker (mitcad#3604): the shared steps of
# tools/ui-browser-isolated-body-marker-test.sh in the Qt frontend, the
# marker on the bodies isolated themselves, both markers on a body also not
# selectable, left of the eye in both its places.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-browser-isolated-body-marker
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-browser-isolated-body-marker-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-browser-isolated-body-marker")
  set_tests_properties(app.ui-macos-browser-isolated-body-marker PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
