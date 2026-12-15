# SPDX-License-Identifier: MIT
# The command Repeat's own key (mitcad#2052): Space given to Repeat in
# Keyboard Shortcuts repeats the last command of the environment shown
# (mitcad#4632: Extrude and Create Sketch in the 3D view, Line in a sketch,
# Dimension in an open drawing), and not in a panel, a running tool, the
# browser or a rename; the Linux test's shared input script.
add_test(NAME app.ui-windows-repeat-key
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-repeat-key-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-repeat-key"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-repeat-key PROPERTIES TIMEOUT 360)
