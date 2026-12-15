# SPDX-License-Identifier: MIT
# The orientation cube's Style (mitcad#4774, GitHub mitcad/Mitcad#1638):
# Plain from Preferences > Display at once, cancelled, saved, over a white
# and a dark background, the hover, Glass again as before, a face click.
# The Linux test's shared input script (tools/ui-cube-style-test.sh).
add_test(NAME app.ui-windows-cube-style
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cube-style-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cube-style"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cube-style PROPERTIES TIMEOUT 300)
