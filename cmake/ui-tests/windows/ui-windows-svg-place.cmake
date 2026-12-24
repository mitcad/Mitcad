# SPDX-License-Identifier: MIT
# Insert SVG's placement panel by its handles (mitcad#5709, mitcad#5901,
# mitcad#5904): a corner and the middle's square dragged, OK in one undo
# step, the steps tools/ui-scripts/svg-place.mitcad-ui shares with
# app.ui-macos-svg-place, in the Docked and the Floating layout.
add_test(NAME app.ui-windows-svg-place
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-svg-place-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-svg-place"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-svg-place PROPERTIES TIMEOUT 660)
