# SPDX-License-Identifier: MIT
# The Start page at display scales 1, 1.25 and 1.5 (mitcad#2975, GitHub
# mitcad/Mitcad#979: white at 125 %), Floating and Docked: placed over the
# whole view, painted and presented at launch, after Home and after a
# resize, on a repaint of the whole window too; a recent design's card and
# New Design answer, and the design's view draws; the Linux test's shared
# input scripts.
add_test(NAME app.ui-windows-start-page-scale
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-page-scale-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-page-scale"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-page-scale PROPERTIES TIMEOUT 900)
