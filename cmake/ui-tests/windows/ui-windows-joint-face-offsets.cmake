# SPDX-License-Identifier: MIT
# Joint's face points, offsets measured from faces and its icon rows
# (mitcad#5789): Corner and Edge midpoint on a face, X Offset snapped flush
# by its arrow, the axis colors, Type, Slide Along and Animate as icon
# rows. The Linux test's shared input script
# (tools/ui-joint-face-offsets-test.sh).
add_test(NAME app.ui-windows-joint-face-offsets
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-joint-face-offsets-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-joint-face-offsets"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-joint-face-offsets PROPERTIES TIMEOUT 300)
