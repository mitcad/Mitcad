# SPDX-License-Identifier: MIT
# V-Carve's text and whole sketches (mitcad#5836): a sketch text picked
# whole, a typed text, a sketch picked whole, regenerated after save and
# reopen, Edit as Sketch, Preserve Order and the Flat Depth's Flat
# Stepover. The Linux test's shared input script (tools/ui-cam-v-carve-test.sh,
# tools/ui-scripts/cam-v-carve.mitcad-ui), run by tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-cam-v-carve
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name cam-v-carve
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-v-carve"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-v-carve PROPERTIES TIMEOUT 600)
