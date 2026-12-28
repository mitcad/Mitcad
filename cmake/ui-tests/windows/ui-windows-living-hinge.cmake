# SPDX-License-Identifier: MIT
# Living Hinge (mitcad#7214): the Linux test's shared input script
# (tools/ui-living-hinge-test.sh, tools/ui-scripts/living-hinge.mitcad-ui).
add_test(NAME app.ui-windows-living-hinge
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-living-hinge-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-living-hinge"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-living-hinge PROPERTIES TIMEOUT 240)
