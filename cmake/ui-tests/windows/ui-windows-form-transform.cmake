# SPDX-License-Identifier: MIT
# Edit Form's Transform (mitcad#5529): a face of a box cage turned and
# moved by its fields as one undo step that Undo Last Edit takes back
# whole, its arrows, rings and plane squares, and the XY square dragged.
# The Linux test's shared input script (tools/ui-form-transform-test.sh).
add_test(NAME app.ui-windows-form-transform
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-form-transform-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-form-transform"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-form-transform PROPERTIES TIMEOUT 360)
