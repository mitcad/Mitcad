# SPDX-License-Identifier: MIT
# Copy and Paste of bodies between designs (mitcad#4094): bodies and an
# occurrence copied in one design window paste into another window's active
# component as bodies at the same relative placement, Move/Copy places them,
# Combine cuts with them and Undo takes the paste back in one step, in the
# Floating and the Docked layout. The Linux test's shared input script.
add_test(NAME app.ui-windows-body-paste
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-body-paste-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-body-paste"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-body-paste PROPERTIES TIMEOUT 600)
