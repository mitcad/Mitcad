# SPDX-License-Identifier: MIT
# The European grades of the bundled material dataset (mitcad#7235): S355J2
# found by its number, the grades of one region alone, and a grade given to a
# body from the Material tool. The Linux test's shared input script
# (tools/ui-european-materials-test.sh,
# tools/ui-scripts/european-materials.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-european-materials
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name european-materials
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-european-materials"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-european-materials PROPERTIES TIMEOUT 300)
