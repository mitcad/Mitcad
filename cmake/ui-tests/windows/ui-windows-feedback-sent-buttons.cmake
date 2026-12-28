# SPDX-License-Identifier: MIT
# Report Sent's buttons after a report from Send Feedback (mitcad#7095): the
# shared steps of tools/ui-feedback-sent-buttons-test.sh against mitcad-cli's
# stand-in service, Preview pressed twice while it waits for the policy.
add_test(NAME app.ui-windows-feedback-sent-buttons
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-feedback-sent-buttons-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-feedback-sent-buttons"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-feedback-sent-buttons PROPERTIES TIMEOUT 300)
