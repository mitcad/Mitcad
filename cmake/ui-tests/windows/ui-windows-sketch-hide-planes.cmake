# SPDX-License-Identifier: MIT
# The origin planes and construction planes hidden while a 2D sketch is
# edited and shown again after it, a 3D sketch keeping them, and the
# Preferences checkbox that turns it off (mitcad#3315). The Linux test's
# shared input script (tools/ui-sketch-hide-planes-test.sh).
add_test(NAME app.ui-windows-sketch-hide-planes
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-hide-planes-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-hide-planes"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-hide-planes PROPERTIES TIMEOUT 300)
