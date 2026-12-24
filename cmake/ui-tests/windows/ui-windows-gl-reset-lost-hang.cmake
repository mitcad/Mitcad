# SPDX-License-Identifier: MIT
# The window stops answering after the 3D view was lost (mitcad#5863): the
# hang watchdog writes the recovery copy with the last change, then shows
# the system's message box, which names the copies only when they are there;
# the Linux test's shared input script.
add_test(NAME app.ui-windows-gl-reset-lost-hang
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-gl-reset-lost-hang-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-gl-reset-lost-hang"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-gl-reset-lost-hang PROPERTIES TIMEOUT 600)
