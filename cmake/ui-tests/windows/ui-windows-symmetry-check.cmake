# SPDX-License-Identifier: MIT
# Symmetry Check (mitcad#3867): a 20 mm box centred on the origin checked
# about the origin's YZ plane, every face symmetric within 0.01 mm; kept as
# Symmetry1, hidden, shown, edited, saved, deleted and undone. The Linux
# test's shared input script (tools/ui-symmetry-check-test.sh).
add_test(NAME app.ui-windows-symmetry-check
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-symmetry-check-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-symmetry-check"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-symmetry-check PROPERTIES TIMEOUT 360)
