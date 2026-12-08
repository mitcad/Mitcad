# SPDX-License-Identifier: MIT
# Extend's negative Distance and its Extent To Object (mitcad#3735): a
# setback of a surface's edge, To Object up to a sketch curve and a face,
# the target moved, an invalid target refused in words, saved and opened
# again. The Linux test's shared input scripts
# (tools/ui-extend-setback-to-test.sh).
add_test(NAME app.ui-windows-extend-setback-to
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-extend-setback-to-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-extend-setback-to"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-extend-setback-to PROPERTIES TIMEOUT 700)
