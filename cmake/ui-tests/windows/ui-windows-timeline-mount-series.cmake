# SPDX-License-Identifier: MIT
# Three mounts one Mount Component panel made with Shift + click on Mount
# are one cell of the timeline (mitcad#7328), each edited alone. The shared
# steps tools/ui-scripts/timeline-mount-series.mitcad-ui.
add_test(NAME app.ui-windows-timeline-mount-series
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-timeline-mount-cell-test.ps1" -Steps timeline-mount-series
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-timeline-mount-series"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-timeline-mount-series PROPERTIES TIMEOUT 300)
