# SPDX-License-Identifier: MIT
# Curve on Face's held ends marked where they are held and its ends snapped
# onto curves (mitcad#4413): the Linux test's shared input script
# (tools/ui-curve-on-face-snap-test.sh,
# tools/ui-scripts/curve-on-face-snap.mitcad-ui).
add_test(NAME app.ui-windows-curve-on-face-snap
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-curve-on-face-snap-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-curve-on-face-snap"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-curve-on-face-snap PROPERTIES TIMEOUT 240)
