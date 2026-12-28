# SPDX-License-Identifier: MIT
# The History list's marker dragged through offset planes, to a scrolling
# list's edges, released outside it and ended by a modal dialog, in the
# Floating layout (mitcad#3842): the second run of
# tools/ui-timeline-history-list-test.sh.
add_test(NAME app.ui-windows-timeline-history-list-drag
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-timeline-history-list-test.ps1" -Run drag
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-timeline-history-list-drag"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-timeline-history-list-drag PROPERTIES TIMEOUT 480)
