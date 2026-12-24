# SPDX-License-Identifier: MIT
# Linked leaders, offsets and views placed by a point (mitcad#6174): Plot to
# Sheet's Base Point, Place by Point, Linked Leader, View Offset and Edit
# Link by clicks and typed values.
add_test(NAME app.ui-windows-drawing-links-6174
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-links-6174-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-links-6174"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-links-6174 PROPERTIES TIMEOUT 420)
