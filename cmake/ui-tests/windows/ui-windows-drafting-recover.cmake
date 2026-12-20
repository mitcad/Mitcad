# SPDX-License-Identifier: MIT
# Recover of a damaged DXF file (mitcad#5229): a synthetic plate cut inside
# its circle refused by File > Open, Recover offered and taken, the new
# design's drawing holding the two lines, drawn on its Model tab.
add_test(NAME app.ui-windows-drafting-recover
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-recover-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-recover"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-recover PROPERTIES TIMEOUT 400)
