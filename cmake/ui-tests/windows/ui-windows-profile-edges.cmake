# SPDX-License-Identifier: MIT
# Body edges as the profile of Extrude and Revolve (mitcad#5020): a
# countersink's top circle extruded and revolved without a sketch, two open
# top edges a surface only. The Linux test's shared input script
# (tools/ui-profile-edges-test.sh).
add_test(NAME app.ui-windows-profile-edges
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-profile-edges-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-profile-edges"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-profile-edges PROPERTIES TIMEOUT 300)
