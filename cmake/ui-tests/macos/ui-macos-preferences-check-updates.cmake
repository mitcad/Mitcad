# SPDX-License-Identifier: MIT
# Check for Updates… on the Updates page of the Settings window
# (mitcad#3838): the shared steps of tools/ui-preferences-check-updates-test.sh
# in the Qt frontend with the update tests' fake offer (the test driver's
# step update-fake-offer, in any build).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-preferences-check-updates
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-preferences-check-updates-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-preferences-check-updates")
  set_tests_properties(app.ui-macos-preferences-check-updates PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
