# SPDX-License-Identifier: MIT
# Edit Sketch of a component that only a joint after its sketch places
# (mitcad#6125): its curves, dimensions and constraints where the joint has
# it, for a 2D and a 3D sketch. The Linux test's shared input script
# (tools/ui-jointed-component-sketch-test.sh).
add_test(NAME app.ui-windows-jointed-component-sketch
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-jointed-component-sketch-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-jointed-component-sketch"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-jointed-component-sketch PROPERTIES TIMEOUT 240)
