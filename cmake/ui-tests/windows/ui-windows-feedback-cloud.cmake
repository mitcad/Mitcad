# SPDX-License-Identifier: MIT
# Feedback through MitCad Cloud (mitcad#1961): the shared steps of
# tools/ui-feedback-cloud-test.sh against mitcad-cli's stand-in service:
# Send Feedback to MitCad Cloud with Who Sees It, Me Too, My Reports.
add_test(NAME app.ui-windows-feedback-cloud
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-feedback-cloud-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-feedback-cloud"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-feedback-cloud PROPERTIES TIMEOUT 300)
