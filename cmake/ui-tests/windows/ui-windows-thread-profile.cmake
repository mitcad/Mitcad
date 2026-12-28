# SPDX-License-Identifier: MIT
# Threads with diameters of their own in the Thread panel (mitcad#7288): a
# custom thread's profile shown apart from its Major Diameter, saved
# unchanged and edited, imported values kept through other edits, in the
# Floating and the Docked layout. The Linux test's shared input script
# (tools/ui-thread-profile-test.sh).
add_test(NAME app.ui-windows-thread-profile
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-thread-profile-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-thread-profile"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-thread-profile PROPERTIES TIMEOUT 300)
