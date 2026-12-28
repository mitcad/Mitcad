# SPDX-License-Identifier: MIT
# Report Sent's buttons after a report from Send Feedback (mitcad#7095): the
# shared steps of tools/ui-feedback-sent-buttons-test.sh against mitcad-cli's
# stand-in service, Preview pressed twice while it waits for the policy.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-feedback-sent-buttons
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-feedback-sent-buttons-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-feedback-sent-buttons")
  set_tests_properties(app.ui-macos-feedback-sent-buttons PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
