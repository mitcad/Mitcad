# SPDX-License-Identifier: MIT
# Assembly projections (mitcad#3557, follow-up of mitcad#3496): a part
# edited in place projects its assembly's plate with Link to Assembly,
# Freeze Projection in the MODIFY menu and the context menu, Update Assembly
# Projections in the context menu and the command search, Freeze
# Projection's Undo, Floating and Docked. The Linux test is
# tools/ui-assembly-projections-test.sh.
add_test(NAME app.ui-windows-assembly-projections
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-assembly-projections-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-assembly-projections" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-assembly-projections PROPERTIES TIMEOUT 840)
