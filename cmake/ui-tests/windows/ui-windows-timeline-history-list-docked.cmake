# SPDX-License-Identifier: MIT
# The timeline's History list in the Docked layout (mitcad#2427): the steps
# of tools/ui-timeline-history-list-docked-test.sh.
add_test(NAME app.ui-windows-timeline-history-list-docked
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-timeline-history-list-test.ps1" -Run docked
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-timeline-history-list-docked"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-timeline-history-list-docked PROPERTIES TIMEOUT 300)
