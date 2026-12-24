# SPDX-License-Identifier: MIT
# The window resized, maximized and restored while the Start page shows
# (mitcad#6376, GitHub mitcad/Mitcad#1890): none of the view's controls
# (the orientation cube's Home, Pan and Zoom buttons) above the page at any
# turn of the event loop, and they show and work after New Design, in the
# Floating and the Docked layout; the Linux test's shared input script.
add_test(NAME app.ui-windows-start-page-resize
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-page-resize-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-page-resize"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-page-resize PROPERTIES TIMEOUT 300)
