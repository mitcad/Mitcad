# SPDX-License-Identifier: MIT
# Editing the Bill of Materials (mitcad#3538, its UI test mitcad#3601),
# Docked and Floating: cells set in place, the drawing's table and
# balloons, Project Settings' Part numbering, the Project scope and Assign
# Missing Part Numbers. The Linux test's shared input script
# (tools/ui-bom-edit-test.sh).
add_test(NAME app.ui-windows-bom-edit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-bom-edit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-bom-edit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-bom-edit PROPERTIES TIMEOUT 900)
