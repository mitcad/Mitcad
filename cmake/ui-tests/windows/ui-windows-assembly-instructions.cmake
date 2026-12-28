# SPDX-License-Identifier: MIT
# Assembly instructions (mitcad#7285): Create Drawing's kind with Auto
# Explode from the dialog, a step's Note, Create Instructions… of the Explode
# panel and a base view's Step. The Linux test's shared input script
# (tools/ui-assembly-instructions-test.sh).
add_test(NAME app.ui-windows-assembly-instructions
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-assembly-instructions-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-assembly-instructions"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-assembly-instructions PROPERTIES TIMEOUT 480)
