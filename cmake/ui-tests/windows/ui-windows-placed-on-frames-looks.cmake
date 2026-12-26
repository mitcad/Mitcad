# SPDX-License-Identifier: MIT
# Placed components keep their appearances in the shaded view while the
# next ones are placed on their mount frames (mitcad#6848): the color of
# the object that draws each body, and the pixels. The Linux test's shared
# input script (tools/ui-placed-on-frames-looks-test.sh).
add_test(NAME app.ui-windows-placed-on-frames-looks
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-placed-on-frames-looks-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-placed-on-frames-looks"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-placed-on-frames-looks PROPERTIES TIMEOUT 300)
