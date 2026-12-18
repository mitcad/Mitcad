# SPDX-License-Identifier: MIT
# The floated panels without task bar buttons of their own (mitcad#4368,
# after mitcad#4326; GitHub mitcad/Mitcad#1488): the Browser floated with
# its Float button, the Command panel at a place, the Timeline hidden and
# shown again from View > Panels, then the three restored floating at the
# next start; after each, every panel's native window is owned by the main
# window's (GetWindow GW_OWNER), has no WS_EX_APPWINDOW and is still a
# normal window (title bar, sizing borders, maximize box). The Linux test's
# shared input scripts (tools/ui-floating-panel-owner-test.sh, which reads
# the X11 properties with xprop).
add_test(NAME app.ui-windows-floating-panel-owner
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-floating-panel-owner-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-floating-panel-owner"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-floating-panel-owner PROPERTIES TIMEOUT 600)
