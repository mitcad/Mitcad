# SPDX-License-Identifier: MIT
# A sketch's construction geometry through a drawing and back
# (mitcad#5190): a drawing's copy of a sketch's construction line and center
# line, with a circle of the drawing's own on the layer construction,
# pasted by the sketch's Paste as a construction line, a center line and
# profile geometry.
add_test(NAME app.ui-windows-drafting-sketch-construction
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-sketch-construction-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-sketch-construction"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-sketch-construction PROPERTIES TIMEOUT 240)
