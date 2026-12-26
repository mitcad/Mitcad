# SPDX-License-Identifier: MIT
# Nozzle assignments per plate (mitcad#6676), the Linux test's shared input
# script: a project's assignments imported onto the plate chosen, changed,
# undone and cleared in Plate Settings, two plates sent with their own.
add_test(NAME app.ui-windows-plate-nozzles
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-plate-nozzles-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-plate-nozzles"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-plate-nozzles PROPERTIES TIMEOUT 420)
