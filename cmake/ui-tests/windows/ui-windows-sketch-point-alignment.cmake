# SPDX-License-Identifier: MIT
# Resting the pointer on a sketch point acquires it for its alignment guides
# (mitcad#4282, mitcad#5755, mitcad#5775): a circle's centre and a
# rectangle's corners held level or plumb with acquired points and a line's
# midpoint, nothing acquired with Snap to point alignment off. The Linux
# test's shared input script (tools/ui-sketch-point-alignment-test.sh).
add_test(NAME app.ui-windows-sketch-point-alignment
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-point-alignment-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-point-alignment"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-point-alignment PROPERTIES TIMEOUT 300)
