# SPDX-License-Identifier: MIT
# The Start page's MitCad Cloud card's Activity (mitcad#2347): the shared
# steps of tools/ui-start-activity-test.sh against mitcad-cli's stand-in
# service: the newest entries with the unread count, read marks, a click to
# the publication's page and Show All.
add_test(NAME app.ui-windows-start-activity
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-activity-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-activity"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-activity PROPERTIES TIMEOUT 240)
