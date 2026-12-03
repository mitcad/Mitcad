# SPDX-License-Identifier: MIT
# The design's form in Edit Parameters (mitcad#2691): the Form tab of a
# shelf bracket's published parameters, Width typed, Holes hiding and
# showing Hole_D, Hole_D's reset button, Finish chosen and Form Properties…
# giving Hole_D a label. The Linux test's shared input script
# (tools/ui-parameter-form-test.sh).
add_test(NAME app.ui-windows-parameter-form
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-parameter-form-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-parameter-form"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-parameter-form PROPERTIES TIMEOUT 300)
