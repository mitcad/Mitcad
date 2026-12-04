# SPDX-License-Identifier: MIT
# A field's preference link (mitcad#3246): the shared steps of
# tools/ui-preference-links-test.sh in the Settings window of the Qt
# frontend, and the Show profiles button while Settings is already open on
# another page.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-preference-links
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-preference-links-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-preference-links")
  set_tests_properties(app.ui-macos-preference-links PROPERTIES
    TIMEOUT 400 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
