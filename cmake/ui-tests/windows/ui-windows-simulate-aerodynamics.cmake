# SPDX-License-Identifier: MIT
# Aerodynamics studies and Test Flight in the Simulate workspace (mitcad#6073,
# mitcad#6077): a glider read, solved and shown at the sliders' flight, a
# flight mode, and a test flight, in the Floating and the Docked layout; the
# Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-aerodynamics
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-aerodynamics-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-aerodynamics"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-aerodynamics PROPERTIES TIMEOUT 100)
