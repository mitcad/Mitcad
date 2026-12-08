# SPDX-License-Identifier: MIT
# Paste and Paste New check the Browser row they are chosen on
# (mitcad#3658, GitHub mitcad/Mitcad#1257): on the root's row or another
# component's that is not active, both are refused with guidance and make
# nothing; after Activate Component, Paste there works. The Linux test's
# shared input script.
add_test(NAME app.ui-windows-paste-target
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-paste-target-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-paste-target"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-paste-target PROPERTIES TIMEOUT 240)
