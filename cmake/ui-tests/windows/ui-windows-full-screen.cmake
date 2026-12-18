# SPDX-License-Identifier: MIT
# View > Full Screen (mitcad#3100, GitHub mitcad/Mitcad#937) in the Floating
# and the Docked layout: F11 and the View menu enter and leave full screen
# from a normal and a maximized window, the check mark follows the window,
# a command's panel through the change, and F11 kept as a user's own key;
# in full screen the drop-downs, the workspace list and Command Search open
# and work, and the window keeps the border that shows them over it
# (mitcad#4097).
# The Linux test's shared input scripts (tools/ui-full-screen-test.sh).
add_test(NAME app.ui-windows-full-screen
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-full-screen-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-full-screen"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-full-screen PROPERTIES TIMEOUT 600)
