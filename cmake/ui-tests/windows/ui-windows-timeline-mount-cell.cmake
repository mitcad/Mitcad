# SPDX-License-Identifier: MIT
# A Build mount's timeline cell (mitcad#4578): one cell for the mount, a
# click editing it, the list of what it contains over the cell, a row's
# warning, the mount dissolved before its joint is edited on its own,
# Cancel and Undo bringing it back. The shared steps
# tools/ui-scripts/timeline-mount-cell.mitcad-ui.
add_test(NAME app.ui-windows-timeline-mount-cell
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-timeline-mount-cell-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-timeline-mount-cell"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-timeline-mount-cell PROPERTIES TIMEOUT 300)
