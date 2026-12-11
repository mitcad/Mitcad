# SPDX-License-Identifier: MIT
# Curve on Face on another component's face, held at another component's
# curve (mitcad#4183): the Linux test's shared input script
# (tools/ui-curve-on-face-linked-test.sh,
# tools/ui-scripts/curve-on-face-linked.mitcad-ui).
add_test(NAME app.ui-windows-curve-on-face-linked
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-curve-on-face-linked-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-curve-on-face-linked"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-curve-on-face-linked PROPERTIES TIMEOUT 240)
