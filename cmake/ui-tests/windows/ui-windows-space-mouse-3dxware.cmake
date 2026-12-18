# SPDX-License-Identifier: MIT
# The 3DxWare driver (mitcad#2152, GitHub mitcad/Mitcad#529): with the
# stand-in for its runtime (MITCAD_TEST_3DXWARE), in the Floating layout,
# the design window has no native window of its own, the screen beside the
# Floating cards shows the view's background where the system draws it, and
# the driver connects ("via 3DxWare"); with a second design opened and
# closed, the first design still gets the input and the stand-in opened
# its device once (mitcad#2297). The driver session follows a design to a
# new window and back, and the stand-in's driver stops, its device closes
# and goes and each comes back: no call on a closed or lost session, the
# runtime initialized once and kept for the process (mitcad#5138).
add_test(NAME app.ui-windows-space-mouse-3dxware
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-space-mouse-3dxware-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-space-mouse-3dxware"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-space-mouse-3dxware PROPERTIES TIMEOUT 300)
