# SPDX-License-Identifier: MIT
# The pointer picks over a component that drags and is the move cursor only
# during a drag, and Undo and Redo take the drags that posed components in
# their order among the design's edits (mitcad#7378), Floating and Docked.
# The shared steps of the Linux test tools/ui-drag-warning-test.sh.
add_test(NAME app.ui-windows-drag-undo
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drag-undo-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drag-undo" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drag-undo PROPERTIES TIMEOUT 480)
