# SPDX-License-Identifier: MIT
# Drawing and dimensioning a box on a drawing's Model tab (mitcad#5346):
# Create Drawing, the ribbon's Rectangle and Line on the Model tab drawing
# by clicks, dimensions tied to the boxes by corners and sides, following
# them stretched.
add_test(NAME app.ui-windows-drafting-model-box
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-model-box-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-model-box"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-model-box PROPERTIES TIMEOUT 300)
