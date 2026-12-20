# SPDX-License-Identifier: MIT
# Sketch interop of 2D drafting (mitcad#4754): a sketch's line copied and
# pasted by a drawing's PasteClip, a drawing's circle copied by CopyBase
# and pasted by the sketch's Paste, each one undo step.
add_test(NAME app.ui-windows-drafting-sketch-interop
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-sketch-interop-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-sketch-interop"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-sketch-interop PROPERTIES TIMEOUT 240)
