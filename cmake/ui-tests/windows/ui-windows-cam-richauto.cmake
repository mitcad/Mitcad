# SPDX-License-Identifier: MIT
# The RichAuto DSP controller (mitcad#6457): chosen for a setup and for the
# machine, Post Process... refused by hand and written, Save as My Post's
# copy, in the Floating and the Docked layout. The Linux test's shared
# input script (tools/ui-cam-richauto-test.sh).
add_test(NAME app.ui-windows-cam-richauto
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-richauto-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-richauto"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-richauto PROPERTIES TIMEOUT 420)
