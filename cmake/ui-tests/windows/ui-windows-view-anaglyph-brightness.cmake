# SPDX-License-Identifier: MIT
# Anaglyph 3D keeps the mono picture's brightness (mitcad#5172): the
# background and the front face as bright with View > Anaglyph 3D on as
# off, in the Dark theme's visual styles and in the Light theme. The Linux
# test's shared input script (tools/ui-view-anaglyph-brightness-test.sh).
add_test(NAME app.ui-windows-view-anaglyph-brightness
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-view-anaglyph-brightness-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-view-anaglyph-brightness"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-view-anaglyph-brightness PROPERTIES TIMEOUT 210)
