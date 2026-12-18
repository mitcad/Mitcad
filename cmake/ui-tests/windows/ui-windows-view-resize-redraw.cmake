# SPDX-License-Identifier: MIT
# The 3D view drawn again in full after each window resize and still
# answering afterwards, in the Floating and the Docked layout (mitcad#2967,
# GitHub mitcad/Mitcad#980), with the samples the view chose throughout
# (none on Intel's driver, mitcad#2874, four by default elsewhere); then the
# empty view's orbit and pan, their timing printed. The Linux test's
# shared input script (tools/ui-view-resize-redraw-test.sh).
add_test(NAME app.ui-windows-view-resize-redraw
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-view-resize-redraw-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-view-resize-redraw"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-view-resize-redraw PROPERTIES TIMEOUT 420)
