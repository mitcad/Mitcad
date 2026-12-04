# SPDX-License-Identifier: MIT
# The Undercut controls of Thread and of Hole's tapped threads
# (mitcad#3137, mitcad#3309): a normal undercut on an M6x1 thread at a
# shoulder and a short recess in an M10x1.5 tapped hole, a typed width
# kept through a size change. The Linux test's shared input script
# (tools/ui-thread-undercut-test.sh).
add_test(NAME app.ui-windows-thread-undercut
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-thread-undercut-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-thread-undercut"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-thread-undercut PROPERTIES TIMEOUT 300)
