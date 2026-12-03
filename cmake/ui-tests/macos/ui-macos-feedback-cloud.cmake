# SPDX-License-Identifier: MIT
# Feedback through MitCad Cloud (mitcad#1961): the shared steps of
# tools/ui-feedback-cloud-test.sh against mitcad-cli's stand-in service:
# Send Feedback to MitCad Cloud with Who Sees It, Me Too, My Reports.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-feedback-cloud
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-feedback-cloud-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-feedback-cloud")
  set_tests_properties(app.ui-macos-feedback-cloud PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
