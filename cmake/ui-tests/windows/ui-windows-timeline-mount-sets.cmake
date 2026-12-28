# SPDX-License-Identifier: MIT
# Five mounts made by Count are one cell of the timeline (mitcad#7328): the
# tree of its mounts in the strip, in the list on hover and in the History
# list, and one or all of them taken out, separated and deleted. The shared
# steps tools/ui-scripts/timeline-mount-sets.mitcad-ui.
add_test(NAME app.ui-windows-timeline-mount-sets
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-timeline-mount-cell-test.ps1" -Steps timeline-mount-sets
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-timeline-mount-sets"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-timeline-mount-sets PROPERTIES TIMEOUT 300)
