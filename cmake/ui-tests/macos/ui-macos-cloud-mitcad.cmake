# SPDX-License-Identifier: MIT
# MitCad Cloud projects (mitcad#1957): the shared steps of
# tools/ui-cloud-mitcad-test.sh against mitcad-cli's stand-in service:
# sign in, open, save, someone else's edit lock, Rights….
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cloud-mitcad
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cloud-mitcad-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cloud-mitcad")
  set_tests_properties(app.ui-macos-cloud-mitcad PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
