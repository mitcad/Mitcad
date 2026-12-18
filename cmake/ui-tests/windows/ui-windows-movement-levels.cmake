# SPDX-License-Identifier: MIT
# The Mode's movement levels (mitcad#5279): Joints, Play and a read-only
# window's posing. The Linux test's shared input script
# (tools/ui-movement-levels-test.sh).
add_test(NAME app.ui-windows-movement-levels
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-movement-levels-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-movement-levels"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-movement-levels PROPERTIES TIMEOUT 300)
