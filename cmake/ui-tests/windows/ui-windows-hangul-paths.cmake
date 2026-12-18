# SPDX-License-Identifier: MIT
# A design whose folder and file are named in Hangul opened, edited, saved,
# saved under another Hangul name, exported as PDF, SVG and DXF under
# Hangul names and opened again (mitcad#4011), on the VM's default,
# non-Korean system locale: no path goes through the ANSI code page. The
# Linux test's shared input script (tools/ui-hangul-paths-test.sh).
add_test(NAME app.ui-windows-hangul-paths
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-hangul-paths-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-hangul-paths"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-hangul-paths PROPERTIES TIMEOUT 300)
