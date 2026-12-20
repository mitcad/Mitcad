# SPDX-License-Identifier: MIT
# Annotation scaling of 2D drafting (mitcad#4901): an annotative text at
# the same paper size in viewports at 1:50 and 1:5, Annotation Scale and
# Scale List typed on the command line.
add_test(NAME app.ui-windows-drafting-annotation-scaling
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-annotation-scaling-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-annotation-scaling"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-annotation-scaling PROPERTIES TIMEOUT 240)
