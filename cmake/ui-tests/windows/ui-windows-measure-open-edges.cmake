# SPDX-License-Identifier: MIT
# Measure picks and measures single open edges of surface bodies
# (mitcad#6374): one open edge with its length, against a second pick,
# several added up, and the selection card's length of one; the same shared
# script as Linux.
add_test(NAME app.ui-windows-measure-open-edges
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-measure-open-edges-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-measure-open-edges"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-measure-open-edges PROPERTIES TIMEOUT 300)
