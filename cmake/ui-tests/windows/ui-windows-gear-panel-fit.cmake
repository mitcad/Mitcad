# SPDX-License-Identifier: MIT
# The Gear panel's controls whole and reachable (mitcad#2990, GitHub
# mitcad/Mitcad#993): every type icon clicked, no input of the panel logged
# clipped, a low window's form scrolled and OK clicked under it, Floating
# and Docked in English and Floating in Spanish. The Linux test's shared
# input script (tools/ui-gear-panel-fit-test.sh).
add_test(NAME app.ui-windows-gear-panel-fit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-gear-panel-fit-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-gear-panel-fit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-gear-panel-fit PROPERTIES TIMEOUT 900)
