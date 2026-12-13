# SPDX-License-Identifier: MIT
# Sketches of a component placed several times, made on an isolated
# occurrence (mitcad#4455, mitcad#4478): drawn and edited there, also after
# Save, close and Open, with the active component's origin drawn there.
# The Linux test's shared input script
# (tools/ui-isolated-occurrence-sketch-test.sh).
add_test(NAME app.ui-windows-isolated-occurrence-sketch
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-isolated-occurrence-sketch-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-isolated-occurrence-sketch"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-isolated-occurrence-sketch PROPERTIES TIMEOUT 300)
