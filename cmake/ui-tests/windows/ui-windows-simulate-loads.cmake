# SPDX-License-Identifier: MIT
# Load cases, a force into a slanted face, a rotation, the mesh before the
# solve, the reactions and a contact's conductance in the Simulate workspace
# (mitcad#6149) in the Floating and the Docked layout: the Linux test's shared
# input script.
add_test(NAME app.ui-windows-simulate-loads
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-loads-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-loads"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-loads PROPERTIES TIMEOUT 460)
