# SPDX-License-Identifier: MIT
# Saved lofts edited in their panels (mitcad#4625, mitcad#4669, GitHub
# mitcad/Mitcad#1608) from the timeline's strip and its History list: the
# inputs kept through OK, a rail of fixed geometry named in the notice. The
# Linux test's shared input script (tools/ui-loft-edit-inputs-test.sh).
add_test(NAME app.ui-windows-loft-edit-inputs
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-loft-edit-inputs-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-loft-edit-inputs"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-loft-edit-inputs PROPERTIES TIMEOUT 420)
